package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.binary.BinaryOutput
import org.gradle.api.logging.LogLevel
import org.gradle.api.logging.Logger

/**
 * The binary's lines in the build's log: its standard output as it prints, its standard error once the run ends, as
 * warnings when it succeeded and as errors when it failed, so that `--quiet` still shows why.
 */
internal class TaskOutput(private val logger: Logger) : BinaryOutput {
    private val standardError = mutableListOf<String>()

    override fun standardOutput(line: String): Unit = logger.lifecycle(line)

    override fun standardError(line: String) {
        standardError += line
    }

    fun printStandardError(succeeded: Boolean) {
        val level = if (succeeded) LogLevel.WARN else LogLevel.ERROR

        standardError.forEach { logger.log(level, it) }
    }
}
