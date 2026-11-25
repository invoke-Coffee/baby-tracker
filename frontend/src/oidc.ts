/** OpenID Connect: the provider sends the browser back with `?oidc_error=<code>` when it didn't work. */

const problems: Record<string, string> = {
  cancelled: "Sign-in was cancelled at the provider.",
  expired:
    "That sign-in took too long or was started in another browser. Try again.",
  provider:
    "The sign-in provider can’t be reached right now. Try again, or use your password.",
  rejected: "The sign-in provider’s answer wasn’t accepted. Try again.",
  unknown:
    "That account isn’t linked to anyone here. Sign in another way, then link it in Settings.",
  too_many: "Too many sign-in attempts. Wait a few minutes and try again.",
  taken: "That account is already linked to someone else here.",
};

/** What to tell the person for `?oidc_error=…`, or null when there isn't one. */
export function oidcProblem(search: string): string | null {
  const code = new URLSearchParams(search).get("oidc_error");
  if (code === null) return null;
  return (
    problems[code] ?? "Signing in with the provider didn’t work. Try again."
  );
}

/** Full-page navigation, so the provider's redirect comes back to the server. */
export const OIDC_START = "/api/v1/auth/oidc/start";
