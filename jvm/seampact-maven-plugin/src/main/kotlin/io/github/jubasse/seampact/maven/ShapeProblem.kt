package io.github.jubasse.seampact.maven

/** Why the `<configuration>` element at [where] does not convert. */
internal data class ShapeProblem(val where: String, val reason: String, val fix: String) {
    val message: String get() = "The <configuration> element $where $reason"

    /** The lines a build prints for the problem. */
    val text: String get() = "$CODE ($where): $message\n    Fix: $fix"

    companion object {
        const val CODE = "config.maven.shape"
    }
}
