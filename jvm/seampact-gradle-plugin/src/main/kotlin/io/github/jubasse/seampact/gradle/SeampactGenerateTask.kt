package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.LaunchCommand
import org.gradle.api.file.ConfigurableFileCollection
import org.gradle.api.tasks.CacheableTask
import org.gradle.api.tasks.Internal
import org.gradle.api.tasks.OutputDirectories
import org.gradle.api.tasks.OutputFiles
import org.gradle.api.tasks.TaskAction

/**
 * `seampactGenerate`: the pinned binary generates each target entry of the app config into its output root (ADR 0015
 * "Writing files"), the spring-boot roots being main Java sources, and writes the app's OpenAPI documents, each listed
 * document declared as an output file.
 */
@CacheableTask
public abstract class SeampactGenerateTask : SeampactTask() {
    /** Each entry's output root, `<outDir>/<out>`. */
    @get:OutputDirectories
    public abstract val entryRoots: ConfigurableFileCollection

    /** The OpenAPI documents the app's `openapi` lists, with the manifest of each document directory. */
    @get:OutputFiles
    public abstract val documentFiles: ConfigurableFileCollection

    /**
     * The `openapi` directory of the default documents, when the app config has no `openapi` key. Only the IR names
     * those documents, so none is declared before the run, and a directory output would let a cache hit empty a
     * directory holding other files: the task then always runs and is never taken from the build cache.
     */
    @get:Internal
    public abstract val documentDirectories: ConfigurableFileCollection

    init {
        outputs.upToDateWhen { outputsAreKnown() }
        outputs.cacheIf("the app's default OpenAPI documents are known only after the run") { outputsAreKnown() }
    }

    @TaskAction
    public fun generate() {
        runBinary(LaunchCommand.GENERATE, buildDirectory = null)
    }

    // A layout that was not read declares no output: the task runs, and fails with the reason.
    private fun outputsAreKnown(): Boolean = layoutRead.get().problem == null && documentDirectories.isEmpty
}
