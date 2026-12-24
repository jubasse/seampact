package io.github.jubasse.seampact.runner

import java.util.Properties

private const val RUNNER_PROPERTIES = "seampact-runner.properties"

/** The version of the run both plugins share, which is the plugins' own. */
public fun runnerVersion(): String {
    val properties = Properties()
    BuildTool::class.java.getResourceAsStream(RUNNER_PROPERTIES)?.use(properties::load)
        ?: error("The seampact-runner jar holds no $RUNNER_PROPERTIES; it was not built by its own build.")

    return properties.getProperty("version")
}
