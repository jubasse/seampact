// The one version a release gives every package of every ecosystem, and the error the release scripts fail with.

// `MAJOR.MINOR.PATCH`, or a release candidate of it. Every ecosystem takes this one spelling but Python, whose own
// `pythonVersion` gives. The development version has no release candidate.
const RELEASE_VERSION_PATTERN =
  /^(?!0\.0\.0-)(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)(?:-rc\.[1-9]\d*)?$/;
const CANDIDATE_MARK = "-rc.";
const PYTHON_CANDIDATE_MARK = "rc";

/** The accepted forms, as messages name them. */
export const RELEASE_VERSION_FORM = "MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-rc.N";

/** The version every package carries between releases. */
export const DEVELOPMENT_VERSION = "0.0.0";

/** A release or a release candidate, the development version included. */
export function hasReleaseForm(candidate: string): boolean {
  return RELEASE_VERSION_PATTERN.test(candidate);
}

export function isReleaseVersion(candidate: string): boolean {
  return hasReleaseForm(candidate) && candidate !== DEVELOPMENT_VERSION;
}

/** Whether a version of the release form is a release candidate. */
export function isReleaseCandidate(version: string): boolean {
  return version.includes(CANDIDATE_MARK);
}

/** Positive when `left` is above `right`, both `MAJOR.MINOR.PATCH`. */
export function compareVersions(left: string, right: string): number {
  const leftParts = left.split(".").map(Number);
  const rightParts = right.split(".").map(Number);

  for (const [index, part] of leftParts.entries()) {
    const difference = part - (rightParts[index] ?? 0);

    if (difference !== 0) return difference;
  }

  return 0;
}

/**
 * The version as PEP 440 spells it, `0.1.0rc1` for `0.1.0-rc.1`: what pip and uv read in a project, a lock and a
 * distribution's file name. A version the generated code or a runtime carries keeps the release's own spelling.
 */
export function pythonVersion(version: string): string {
  return version.replace(CANDIDATE_MARK, PYTHON_CANDIDATE_MARK);
}

/** A release input or checkout the release cannot go on with; the message names the file and the fix. */
export class ReleaseError extends Error {}

/** The version, or a `ReleaseError` naming the accepted form. */
export function releaseVersion(candidate: string | undefined): string {
  if (candidate === undefined || candidate === "")
    throw new ReleaseError(
      `no release version given: pass it as ${RELEASE_VERSION_FORM}, for example 1.0.0`,
    );

  if (!RELEASE_VERSION_PATTERN.test(candidate))
    throw new ReleaseError(
      `"${candidate}" is not a release version: write ${RELEASE_VERSION_FORM}, without leading zeros and with N ` +
        "from 1; the development version has no release candidate, and no other pre-release is released",
    );

  return candidate;
}

/** The version a pull request's dry run stamps: a release form no real run ever publishes. */
export const DRY_RUN_VERSION = "0.0.1";

export const RUN_MODES = ["real", "dry-run"] as const;

export type RunMode = (typeof RUN_MODES)[number];

/**
 * The version of a run: any release form for a dry run, `DRY_RUN_VERSION` when it names none; a real run names its
 * version and refuses the development version by name.
 */
export function runVersion(candidate: string | undefined, mode: RunMode): string {
  const version = releaseVersion(mode === "dry-run" ? (candidate ?? DRY_RUN_VERSION) : candidate);

  if (mode === "real" && !isReleaseVersion(version))
    throw new ReleaseError(
      `${version} is the development version every package carries between releases: a real run publishes a ` +
        "stamped version, for example 1.0.0",
    );

  return version;
}
