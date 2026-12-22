// The driver of `seampact test client`: it reads the steps the fake server serves, has the client under test
// call each one (`client-under-test.mts`) and posts what the call gave.
import { isRecord, type Outcome, type Step } from "./client-step.mjs";
import { callStep } from "./client-under-test.mjs";

const SERVER_URL_VARIABLE = "SEAMPACT_CLIENT_URL";
const STEPS_PATH = "/__seampact/client/steps";
const OUTCOME_PATH = "/__seampact/client/outcome";

function isStep(value: unknown): value is Step {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    typeof value.api === "string" &&
    typeof value.operation === "string"
  );
}

async function servedSteps(serverUrl: string): Promise<Step[]> {
  const response = await fetch(`${serverUrl}${STEPS_PATH}`);
  const served: unknown = await response.json();

  if (!isRecord(served) || !Array.isArray(served.steps) || !served.steps.every(isStep)) {
    throw new Error(`client driver: ${STEPS_PATH} answered no list of steps.`);
  }

  return served.steps;
}

async function postOutcome(serverUrl: string, step: Step, outcome: Outcome): Promise<void> {
  const response = await fetch(`${serverUrl}${OUTCOME_PATH}`, {
    method: "POST",
    body: JSON.stringify({ step: step.id, outcome }),
  });

  if (!response.ok) {
    throw new Error(
      `client driver: the server refused the outcome of ${step.id}: ${await response.text()}`,
    );
  }
}

const serverUrl = process.env[SERVER_URL_VARIABLE];

if (serverUrl === undefined) {
  throw new Error(
    `client driver: ${SERVER_URL_VARIABLE} is not set; run it with seampact test client.`,
  );
}

// One call at a time: the server takes a request for the first step without an outcome.
for (const step of await servedSteps(serverUrl)) {
  await postOutcome(serverUrl, step, await callStep(serverUrl, step));
}
