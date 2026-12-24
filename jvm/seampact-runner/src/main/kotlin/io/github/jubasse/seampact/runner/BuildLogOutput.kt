package io.github.jubasse.seampact.runner

import io.github.jubasse.seampact.runner.binary.BinaryOutput

/**
 * The binary's lines in a build's log: its standard output as it prints, its standard error once the run ends, as
 * warnings when it succeeded and as errors when it failed, so that a quiet build still shows why.
 */
public class BuildLogOutput(
    private val information: (String) -> Unit,
    private val warning: (String) -> Unit,
    private val error: (String) -> Unit,
) : BinaryOutput {
    private val heldErrorLines = mutableListOf<String>()

    override fun standardOutput(line: String): Unit = information(line)

    override fun standardError(line: String) {
        heldErrorLines += line
    }

    public fun printStandardError(succeeded: Boolean) {
        heldErrorLines.forEach(if (succeeded) warning else error)
    }
}
