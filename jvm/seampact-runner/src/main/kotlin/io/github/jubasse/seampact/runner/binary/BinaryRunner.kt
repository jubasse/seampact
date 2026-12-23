package io.github.jubasse.seampact.runner.binary

import java.io.IOException
import java.io.InputStream
import java.nio.file.Path
import java.util.concurrent.CompletableFuture

/** Where a run's output goes, line by line as the binary prints it. */
public interface BinaryOutput {
    public fun standardOutput(line: String)

    public fun standardError(line: String)
}

/** The outcome of [BinaryRunner.run]. */
public sealed interface BinaryRun {
    /** The binary ran: its exit code, 128 plus the signal's number when a signal stopped it on a POSIX system. */
    public data class Exited(val status: Int) : BinaryRun

    /** The binary was not started. */
    public data class Refused(val failure: BinaryFailure) : BinaryRun
}

/**
 * Runs an installed binary with no shell: the cache is checked and the copy hashed right before the start, the
 * arguments, the environment and the exit code pass through unchanged, and there is no deadline. Its standard input is
 * closed, since a build has none to give.
 */
public object BinaryRunner {
    public fun run(
        binary: VerifiedBinary,
        arguments: List<String>,
        workingDirectory: Path,
        environment: Map<String, String>,
        output: BinaryOutput,
    ): BinaryRun {
        changeSinceInstall(binary)?.let { return BinaryRun.Refused(it) }

        val builder = ProcessBuilder(listOf(binary.path.toString()) + arguments).directory(workingDirectory.toFile())
        builder.environment().clear()
        builder.environment().putAll(environment)

        val process = try {
            builder.start()
        } catch (error: IOException) {
            return BinaryRun.Refused(startFailed(binary, error))
        }

        try {
            process.outputStream.close()
            val errors = CompletableFuture.runAsync { relay(process.errorStream, output::standardError) }
            relay(process.inputStream, output::standardOutput)
            errors.get()

            return BinaryRun.Exited(process.waitFor())
        } finally {
            // A cancelled build interrupts the wait: the binary does not outlive it.
            process.destroy()
        }
    }

    private fun relay(stream: InputStream, print: (String) -> Unit): Unit = stream.bufferedReader().forEachLine(print)

    private fun changeSinceInstall(binary: VerifiedBinary): BinaryFailure? {
        BinaryCache.unsafeEntry(binary.path, binary.cacheRoot)?.let { return it }

        val sha256 = BinaryInstaller.sha256Of(binary.path)
        if (sha256 == binary.sha256) return null

        return BinaryFailure(
            BinaryFailureCode.HASH_MISMATCH,
            "The seampact binary '${binary.path}' has the SHA-256 $sha256 since it was installed; the pin is ${binary.sha256}. It is not run.",
            "Check who can write to the binary cache directory, keep it private to your user, and run the build again.",
        )
    }

    private fun startFailed(binary: VerifiedBinary, error: IOException): BinaryFailure = BinaryFailure(
        BinaryFailureCode.START_FAILED,
        "The seampact binary '${binary.path}' did not start: ${error.message}.",
        "Check that its directory is not mounted `noexec`, and that the binary is a seampact build for this system.",
    )
}
