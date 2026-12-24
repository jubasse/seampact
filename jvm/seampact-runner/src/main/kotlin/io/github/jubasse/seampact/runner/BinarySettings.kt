package io.github.jubasse.seampact.runner

import java.io.Serializable

/** The build file's `binary { }` values (ADR 0010 "Pin"), as a task input. */
public data class BinarySettings(
    val version: String?,
    val sha256ByClassifier: Map<String, String>,
    val path: String?,
    val sha256: String?,
) : Serializable {
    private companion object {
        private const val serialVersionUID: Long = 1
    }
}
