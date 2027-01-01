import { describe, expect, it } from "vitest";
import { isLatestRelease } from "./latest-release.ts";
import {
  DRY_RUN_VERSION,
  isReleaseCandidate,
  pythonVersion,
  ReleaseError,
  releaseVersion,
  runVersion,
} from "./release-version.ts";

describe("the form of a release version", () => {
  it("is MAJOR.MINOR.PATCH, or a release candidate of it counted from 1", () => {
    for (const accepted of ["0.0.0", "0.1.0", "2.0.0", "0.1.0-rc.1", "1.20.3-rc.12"])
      expect(releaseVersion(accepted)).toBe(accepted);
  });

  it("refuses any other form by name, each pre-release of another kind included", () => {
    const refusedVersions = [
      "1.0",
      "01.0.0",
      "v1.0.0",
      "0.1.0-rc",
      "0.1.0-rc.0",
      "0.1.0-rc.01",
      "0.1.0-rc1",
      "0.1.0rc1",
      "0.1.0-rc.1.2",
      "0.1.0-RC.1",
      "0.1.0-alpha.1",
      "0.1.0-beta.1",
      "0.1.0+build.1",
      "0.1.0-rc.1\n",
      "0.0.0-rc.1",
    ];

    for (const refused of refusedVersions) {
      expect(() => releaseVersion(refused), refused).toThrow(ReleaseError);
      expect(() => releaseVersion(refused), refused).toThrow(
        `"${refused}" is not a release version: write MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-rc.N`,
      );
    }
  });

  it("tells a release candidate from a final release", () => {
    expect(isReleaseCandidate("0.1.0-rc.1")).toBe(true);
    expect(isReleaseCandidate("0.1.0")).toBe(false);
  });

  it("spells a release candidate as PEP 440 does for Python, and keeps a final release", () => {
    expect(pythonVersion("0.1.0-rc.1")).toBe("0.1.0rc1");
    expect(pythonVersion("1.20.3-rc.12")).toBe("1.20.3rc12");
    expect(pythonVersion("0.1.0")).toBe("0.1.0");
  });
});

describe("the version of a run", () => {
  it("refuses the development version for a real run, by name, and accepts it for a dry run", () => {
    expect(() => runVersion("0.0.0", "real")).toThrow(
      "0.0.0 is the development version every package carries between releases",
    );
    expect(runVersion("0.0.0", "dry-run")).toBe("0.0.0");
    expect(runVersion(undefined, "dry-run")).toBe(DRY_RUN_VERSION);
    expect(DRY_RUN_VERSION).toBe("0.0.1");
    expect(() => runVersion(undefined, "real")).toThrow("no release version given");
    expect(runVersion("1.0.0", "real")).toBe("1.0.0");
    expect(runVersion("0.1.0-rc.1", "dry-run")).toBe("0.1.0-rc.1");
    expect(runVersion("0.1.0-rc.1", "real")).toBe("0.1.0-rc.1");
  });
});

describe("the latest mark of a release", () => {
  it("goes to a version above every published release only", () => {
    expect(isLatestRelease("1.0.0", [])).toBe(true);
    expect(isLatestRelease("1.2.0", ["v1.1.9", "v1.0.0"])).toBe(true);
    expect(isLatestRelease("1.10.0", ["v1.9.0"])).toBe(true);
    expect(isLatestRelease("1.1.4", ["v1.1.3", "v1.2.0"])).toBe(false);
    expect(isLatestRelease("1.2.0", ["v1.2.0"])).toBe(false);
  });

  it("never goes to a release candidate, nor is held back by one", () => {
    expect(isLatestRelease("0.1.0-rc.1", [])).toBe(false);
    expect(isLatestRelease("2.0.0-rc.1", ["v1.0.0"])).toBe(false);
    expect(isLatestRelease("0.1.0", ["v0.1.0-rc.1"])).toBe(true);
  });

  it("compares the tags of this workflow only", () => {
    expect(isLatestRelease("1.0.0", ["v2.0.0-rc.1", "binary-9.0.0", "v1.0"])).toBe(true);
  });
});
