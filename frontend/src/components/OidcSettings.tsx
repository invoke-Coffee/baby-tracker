import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useLocation } from "react-router";
import { api, call, describe } from "../api";
import { useAuthMethods } from "../auth-methods";
import { oidcProblem } from "../oidc";
import { since } from "../time";

const day = (iso: string) =>
  new Date(iso).toLocaleDateString([], { dateStyle: "medium" });

/** Accounts at the sign-in provider (OpenID Connect) linked to you. Hidden unless it's configured. */
export function OidcSettings() {
  const qc = useQueryClient();
  const location = useLocation();
  const methods = useAuthMethods();
  const provider = methods.data?.oidc;
  const list = useQuery({
    queryKey: ["oidc-identities"],
    queryFn: () => call(api.GET("/api/v1/auth/oidc/identities")),
    enabled: !!provider,
  });
  const link = useMutation({
    mutationFn: () => call(api.POST("/api/v1/auth/oidc/link")),
    onSuccess: ({ url }) => window.location.assign(url),
  });
  const unlink = useMutation({
    mutationFn: (id: string) =>
      call(
        api.DELETE("/api/v1/auth/oidc/identities/{id}", {
          params: { path: { id } },
        }),
      ),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["oidc-identities"] }),
  });
  if (!provider) return null;
  const ids = list.data ?? [];
  const back = oidcProblem(location.search);
  const linked = new URLSearchParams(location.search).get("oidc") === "linked";
  return (
    <section className="card" id="sign-in-with">
      <h2>Sign in with {provider}</h2>
      <p className="muted small">
        Link your {provider} account to sign in with it. Your password and
        passkeys keep working.
      </p>
      {linked && <p role="status">Linked.</p>}
      {back && (
        <p role="alert" className="error">
          {back}
        </p>
      )}
      {ids.length > 0 && (
        <ul className="list">
          {ids.map((i) => (
            <li key={i.id}>
              <div>
                <strong>{i.email ?? provider}</strong>
                <div className="muted small">
                  Linked {day(i.linked_at)} ·{" "}
                  {i.last_used_at
                    ? `last used ${since(i.last_used_at)} ago`
                    : "not used yet"}
                </div>
              </div>
              <button
                onClick={() => unlink.mutate(i.id)}
                disabled={unlink.isPending}
                aria-label={`Unlink ${i.email ?? provider}`}
              >
                Unlink
              </button>
            </li>
          ))}
        </ul>
      )}
      <button
        type="button"
        onClick={() => link.mutate()}
        disabled={link.isPending}
      >
        {link.isPending
          ? "Opening…"
          : ids.length
            ? `Link another ${provider} account`
            : `Link your ${provider} account`}
      </button>
      {(link.isError || unlink.isError) && (
        <p role="alert" className="error">
          {describe(link.error ?? unlink.error)}
        </p>
      )}
    </section>
  );
}
