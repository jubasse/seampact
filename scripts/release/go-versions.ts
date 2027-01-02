// The Go side of the stamp: the `Version` constant of each module that generated code checks. A module has no
// version field of its own: its tag gives the version.
import { lineVersionEdit, type VersionEdit } from "./version-edit.ts";

const GO_VERSION_FILES = ["go/seampact/version.go", "go/seampactecho/version.go"];
const VERSION_CONSTANT = /^(const Version = ")([^"]*)(")$/m;

export function goVersionEdits(root: string, version: string): VersionEdit[] {
  return GO_VERSION_FILES.map((file) =>
    lineVersionEdit(root, file, VERSION_CONSTANT, version, "Version"),
  );
}
