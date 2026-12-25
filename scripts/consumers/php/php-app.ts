// Serves an assembled PHP consumer (Laravel or Symfony) with PHP's built-in server on free ports and waits until its
// control routes answer, so the http suite runs against the app as built.
import { connect, createServer, type Socket } from "node:net";
import { join } from "node:path";
import { type RunningApp, startServedApp } from "../served-app.ts";

export type { RunningApp } from "../served-app.ts";

// Several processes, so a request a case holds in its handler does not keep the next one waiting; PHP shares nothing
// between requests, so the app's state already lives in files.
const SERVER_PROCESSES = 4;

/**
 * Serves the app in [appDirectory] through its `public/index.php`, with [env] added to its environment. Each request
 * goes to a process that runs no other: a worker of `PHP_CLI_SERVER_WORKERS` can accept a connection and then block in
 * the handler of another one, which leaves that connection unanswered while other workers are free.
 */
export async function startPhpApp(
  label: string,
  appDirectory: string,
  env: Readonly<Record<string, string>> = {},
): Promise<RunningApp> {
  const processes = await startPhpProcesses(label, appDirectory, env);
  const dispatcher = createServer({ allowHalfOpen: true }, dispatcherTo(processes));

  await new Promise<void>((resolve) => dispatcher.listen(0, "127.0.0.1", resolve));

  const address = dispatcher.address();

  if (address === null || typeof address === "string") throw new Error("no TCP port was given");

  return {
    baseUrl: `http://127.0.0.1:${address.port}`,
    close: async () => {
      dispatcher.close();
      await closeAll(processes);
    },
  };
}

async function startPhpProcesses(
  label: string,
  appDirectory: string,
  env: Readonly<Record<string, string>>,
): Promise<RunningApp[]> {
  const starts = await Promise.allSettled(
    Array.from({ length: SERVER_PROCESSES }, () =>
      startServedApp({
        label,
        command: "php",
        args: (port) => ["-S", `127.0.0.1:${port}`, "-t", "public", join("public", "index.php")],
        cwd: appDirectory,
        env,
      }),
    ),
  );
  const started = starts.flatMap((start) => (start.status === "fulfilled" ? [start.value] : []));
  const failed = starts.find((start) => start.status === "rejected");

  if (failed !== undefined) {
    await closeAll(started);

    throw failed.reason;
  }

  return started;
}

async function closeAll(processes: readonly RunningApp[]): Promise<void> {
  await Promise.all(processes.map((process) => process.close()));
}

// PHP's built-in server closes the connection after its response, which frees the process for the next request.
function dispatcherTo(processes: readonly RunningApp[]): (client: Socket) => void {
  const idlePorts = processes.map(({ baseUrl }) => Number(new URL(baseUrl).port));
  const waitingClients: Socket[] = [];

  function serveNext(): void {
    const client = waitingClients.find(({ destroyed }) => !destroyed);
    const port = idlePorts[0];

    if (client === undefined || port === undefined) return;

    waitingClients.splice(0, waitingClients.indexOf(client) + 1);
    idlePorts.shift();

    const upstream = connect({ port, host: "127.0.0.1", allowHalfOpen: true });

    client.pipe(upstream).pipe(client);
    // A client that gave up leaves its handler running: the process is free once PHP closes the connection.
    client.once("close", () => {
      upstream.end();
      upstream.resume();
    });
    upstream.once("error", () => client.destroy());
    upstream.once("close", () => {
      idlePorts.push(port);
      serveNext();
    });
  }

  return (client) => {
    client.on("error", () => client.destroy());
    // A connection takes a process with its first bytes, not while it is idle.
    client.once("readable", () => {
      waitingClients.push(client);
      serveNext();
    });
  };
}
