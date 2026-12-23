// The `seampact` binary a consumer's suite runs, named by the environment.
const BINARY_VARIABLE = "SEAMPACT_BIN";

export function seampactBinary(): string {
  const binary = process.env[BINARY_VARIABLE];

  if (binary === undefined) {
    throw new Error(
      `consumer suite: set ${BINARY_VARIABLE} to the seampact binary (cargo build -p seampact-cli, then ${BINARY_VARIABLE}=<repository>/target/debug/seampact).`,
    );
  }

  return binary;
}
