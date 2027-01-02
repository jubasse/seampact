// The Go side of the stamp: the `Version` constant of each module that generated code checks, and the core version
// the echo module requires. A module has no version field of its own: its tag gives the version.
import { lineVersionEdit, type VersionEdit } from "./version-edit.ts";

const GO_VERSION_FILES = ["go/seampact/version.go", "go/seampactecho/version.go"];
const VERSION_CONSTANT = /^(const Version = ")([^"]*)(")$/m;

const ECHO_MODULE_FILE = "go/seampactecho/go.mod";
const CORE_MODULE = "github.com/jubasse/seampact/go/seampact";
// The line of a `require` block; the `replace` line does not start with a tab.
const CORE_REQUIREMENT = /^(\tgithub\.com\/jubasse\/seampact\/go\/seampact v)(\S+)($)/m;

export function goVersionEdits(root: string, version: string): VersionEdit[] {
  return [
    ...GO_VERSION_FILES.map((file) =>
      lineVersionEdit(root, file, VERSION_CONSTANT, version, "Version"),
    ),
    lineVersionEdit(
      root,
      ECHO_MODULE_FILE,
      CORE_REQUIREMENT,
      version,
      `the ${CORE_MODULE} requirement`,
    ),
  ];
}
