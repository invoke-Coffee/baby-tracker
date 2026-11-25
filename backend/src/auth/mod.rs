//! Authentication: the session middleware, the Origin check, and the current user.

pub mod oidc;
pub mod passkeys;
pub mod password;
pub mod session;
pub mod throttle;

use axum::{
    extract::{Request, State},
    http::{Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::CookieJar;

use crate::{AppState, db, error::AppError};

/// The signed-in user, put in request extensions by [`require_session`].
#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub user: db::users::User,
    pub session_id: String,
}

impl CurrentUser {
    pub fn require_admin(&self) -> Result<(), AppError> {
        if self.user.is_admin {
            Ok(())
        } else {
            Err(AppError::Forbidden("admins only"))
        }
    }
}

/// Every state-changing request must come from the app's own origin.
pub async fn check_origin(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        let origin = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok());
        if origin != Some(state.config.app_origin.as_str()) {
            return AppError::OriginMismatch.into_response();
        }
    }
    next.run(req).await
}

/// Loads the session from the cookie, or answers 401. Slides the expiry (at
/// most once a minute) and re-sends the cookie when it does.
pub async fn require_session(
    State(state): State<AppState>,
    jar: CookieJar,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let token = jar
        .get(session::COOKIE)
        .map(|c| c.value().to_owned())
        .ok_or(AppError::Unauthorized)?;
    let id = session::token_id(&token);
    let (user, refreshed) = db::sessions::touch(&state.pool, &id, state.config.session_days)
        .await?
        .ok_or(AppError::Unauthorized)?;
    req.extensions_mut().insert(CurrentUser {
        user,
        session_id: id,
    });
    let resp = next.run(req).await;
    Ok(if refreshed {
        (
            jar.add(session::cookie(token, state.config.session_days)),
            resp,
        )
            .into_response()
    } else {
        resp
    })
}
