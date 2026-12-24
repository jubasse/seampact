package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.LaunchCommand
import org.gradle.api.provider.Property
import org.gradle.api.tasks.Internal
import org.gradle.api.tasks.TaskAction
import org.gradle.work.DisableCachingByDefault
import java.nio.file.Path

/**
 * `seampactCheck`, run by `check`: the pinned binary checks each bundle source, the files `seampactGenerate` writes and
 * the OpenAPI documents against the ones on disk (ADR 0011 `checks`, ADR 0015). Nothing is written.
 */
@DisableCachingByDefault(because = "It checks the files on disk and writes nothing.")
public abstract class SeampactCheckTask : SeampactTask() {
    /** The project's build directory: files under it are never committed, so a missing one is not drift. */
    @get:Internal
    public abstract val buildDirectory: Property<String>

    @TaskAction
    public fun check() {
        runBinary(LaunchCommand.CHECK, Path.of(buildDirectory.get()))
    }
}
