import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { useLocation, useNavigate } from "react-router";
import { api, call, describe, type User } from "../api";
import { useAuthMethods } from "../auth-methods";
import { OIDC_START, oidcProblem } from "../oidc";
import {
  assertionJson,
  passkeyProblem,
  passkeysSupported,
  requestOptions,
} from "../passkey";
import { meKey } from "../me";
import { Version } from "../Version";

export default function Login() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const location = useLocation();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  // With password sign-in turned off, the form is still there for the first admin (recovery).
  const [showPassword, setShowPassword] = useState(false);

  const methods = useAuthMethods();
  const signedIn = (user: User) => {
    qc.setQueryData(meKey, user);
    const from = (location.state as { from?: string } | null)?.from;
    navigate(from && from !== "/login" ? from : "/", { replace: true });
  };
  const login = useMutation({
    mutationFn: () =>
      call(api.POST("/api/v1/auth/login", { body: { username, password } })),
    onSuccess: signedIn,
  });
  const passkey = useMutation({
    mutationFn: async () => {
      const ch = await call(api.POST("/api/v1/auth/passkeys/login/start"));
      const cred = (await navigator.credentials.get({
        publicKey: requestOptions(ch.options),
      })) as PublicKeyCredential | null;
      if (!cred) throw new DOMException("no credential", "NotAllowedError");
      return call(
        api.POST("/api/v1/auth/passkeys/login/finish", {
          body: {
            challenge_id: ch.challenge_id,
            credential: assertionJson(cred),
          },
        }),
      );
    },
    onSuccess: signedIn,
  });

  function submit(e: FormEvent) {
    e.preventDefault();
    login.mutate();
  }

  // A real <form> with name/autocomplete attributes, so password managers
  // offer to fill and save it.
  return (
    <main className="shell narrow">
      <img src="/icon.svg" alt="" width={72} height={72} />
      <h1>Baby Tracker</h1>
      {methods.data?.oidc && (
        <div className="stack oidc-login">
          <a className="button primary" href={OIDC_START}>
            Sign in with {methods.data.oidc}
          </a>
          {oidcProblem(location.search) && (
            <p role="alert" className="error">
              {oidcProblem(location.search)}
            </p>
          )}
        </div>
      )}
      {methods.data?.password === false && !showPassword ? (
        <button
          type="button"
          className="link"
          onClick={() => setShowPassword(true)}
        >
          Use a password (administrator)
        </button>
      ) : (
        <form
          method="post"
          action="/api/v1/auth/login"
          onSubmit={submit}
          className="stack"
          aria-label="Sign in"
        >
          <label>
            Username
            <input
              name="username"
              id="username"
              autoComplete="username"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              required
              value={username}
              onChange={(e) => setUsername(e.target.value)}
            />
          </label>
          <label>
            Password
            <input
              name="password"
              id="password"
              type="password"
              autoComplete="current-password"
              required
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
          {login.isError && (
            <p role="alert" className="error">
              {describe(login.error)}
            </p>
          )}
          <button type="submit" className="primary" disabled={login.isPending}>
            {login.isPending ? "Signing in…" : "Sign in"}
          </button>
        </form>
      )}
      {methods.data?.passkeys && passkeysSupported() && (
        <div className="stack passkey-login">
          <button
            type="button"
            onClick={() => passkey.mutate()}
            disabled={passkey.isPending}
          >
            {passkey.isPending
              ? "Waiting for the passkey…"
              : "Sign in with a passkey"}
          </button>
          {passkey.isError && (
            <p role="alert" className="error">
              {passkeyProblem(passkey.error) ?? describe(passkey.error)}
            </p>
          )}
        </div>
      )}
      <Version />
    </main>
  );
}
