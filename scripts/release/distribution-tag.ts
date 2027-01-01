// The npm tag a publish run goes under: the one the run names, else `next` for a release candidate and `latest` for a
// release, refused when that would move a package's `latest` down to it.
import { compareVersions, isReleaseCandidate, ReleaseError } from "./release-version.ts";

const RELEASE_TAG = "latest";
const CANDIDATE_TAG = "next";
// A name starting with a letter that does not read as a version: npm refuses `1.x`, `v0.1` or `x` as a tag.
const TAG_NAME = /^(?!v*(?:\d|[xX](?:\.|$)))[A-Za-z][A-Za-z0-9._-]*$/;
const COMPARED_PART = /^(\d+\.\d+\.\d+)(?:[-+].*)?$/;
const GIVE_THE_TAG =
  "give the tag of this run with --tag <name>: one of its own, such as release-0.1, leaves `latest` where it is, " +
  "and --tag latest moves it to this version";

/** The version a package of the run has under `latest` on the registry. */
export interface HeldLatest {
  readonly name: string;
  readonly latest: string;
}

/** The tag given on the command line, if any; throws on one npm does not take. */
export function givenTag(tag: string | undefined): string | undefined {
  if (tag !== undefined && !TAG_NAME.test(tag))
    throw new ReleaseError(
      `--tag "${tag}" is not a tag name: npm refuses one it reads as a version range, such as 1.x, v0.1 or x; ` +
        "give a name that starts with a letter and not with a version, such as release-0.1",
    );

  return tag;
}

export function distributionTag(
  version: string,
  tag: string | undefined,
  held: readonly HeldLatest[],
): string {
  if (tag !== undefined) return tag;

  if (isReleaseCandidate(version)) return CANDIDATE_TAG;

  const above = held.filter((holding) => isAbove(holding, version));

  if (above.length > 0)
    throw new ReleaseError(
      `the registry's \`latest\` is above ${version} (${above.map(({ name, latest }) => `${name} is at ${latest}`).join(", ")}), ` +
        `so nothing was published; ${GIVE_THE_TAG}`,
    );

  return RELEASE_TAG;
}

// A release candidate of the version itself is below it, so the numbers alone decide.
function isAbove({ name, latest }: HeldLatest, version: string): boolean {
  const numbers = COMPARED_PART.exec(latest)?.[1];

  if (numbers === undefined)
    throw new ReleaseError(
      `the \`latest\` of ${name} is "${latest}", which cannot be compared with ${version}, so nothing was ` +
        `published; ${GIVE_THE_TAG}`,
    );

  return compareVersions(numbers, version) > 0;
}
