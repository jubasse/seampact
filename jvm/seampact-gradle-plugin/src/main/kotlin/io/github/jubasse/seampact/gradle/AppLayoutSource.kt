package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.AppLayoutRead
import io.github.jubasse.seampact.runner.ArtefactUnresolvedException
import io.github.jubasse.seampact.runner.BinarySettings
import io.github.jubasse.seampact.runner.LaunchSettings
import io.github.jubasse.seampact.runner.readAppLayout
import org.gradle.api.provider.MapProperty
import org.gradle.api.provider.Property
import org.gradle.api.provider.ValueSource
import org.gradle.api.provider.ValueSourceParameters
import java.nio.file.Path

/**
 * The layout of the app, asked of the pinned binary at configuration time. A value source, so the configuration cache
 * asks for it again on each build and is discarded when the layout changes.
 */
internal abstract class AppLayoutSource : ValueSource<AppLayoutRead, AppLayoutSource.Parameters> {
    interface Parameters : ValueSourceParameters {
        val appDirectory: Property<String>
        val dslTree: Property<String>
        val binaryVersion: Property<String>
        val binarySha256ByClassifier: MapProperty<String, String>
        val binaryPath: Property<String>
        val binarySha256: Property<String>
        val binaryCacheDirectory: Property<String>
        val temporaryDirectory: Property<String>

        /** The release artefact the build resolved, or [binaryUnresolved], why it did not; neither for a local binary. */
        val binaryArtefact: Property<String>
        val binaryUnresolved: Property<String>
    }

    override fun obtain(): AppLayoutRead = readAppLayout(
        LaunchSettings(
            buildTool = GRADLE_BUILD_TOOL,
            appDirectory = Path.of(parameters.appDirectory.get()),
            dslTree = parameters.dslTree.orNull,
            dslName = SeampactExtension.DSL_NAME,
            binary = BinarySettings(
                parameters.binaryVersion.orNull,
                parameters.binarySha256ByClassifier.get(),
                parameters.binaryPath.orNull,
                parameters.binarySha256.orNull,
            ),
            binaryCacheDirectory = Path.of(parameters.binaryCacheDirectory.get()),
            temporaryDirectory = Path.of(parameters.temporaryDirectory.get()),
            environment = System.getenv(),
            resolveBinaryArtefact = {
                val artefact = parameters.binaryArtefact.orNull ?: throw ArtefactUnresolvedException(parameters.binaryUnresolved.get())
                Path.of(artefact)
            },
        ),
    )
}
