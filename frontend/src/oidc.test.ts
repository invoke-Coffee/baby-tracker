import { describe, expect, it } from "vitest";
import { oidcProblem } from "./oidc";

describe("oidcProblem", () => {
  it("is null without an error", () => {
    expect(oidcProblem("")).toBeNull();
    expect(oidcProblem("?oidc=linked")).toBeNull();
  });
  it("explains known codes", () => {
    expect(oidcProblem("?oidc_error=unknown")).toMatch(/isn’t linked/);
    expect(oidcProblem("?oidc_error=taken")).toMatch(/someone else/);
  });
  it("has a fallback for anything else", () => {
    expect(oidcProblem("?oidc_error=%3Cscript%3E")).toMatch(/didn’t work/);
  });
});
