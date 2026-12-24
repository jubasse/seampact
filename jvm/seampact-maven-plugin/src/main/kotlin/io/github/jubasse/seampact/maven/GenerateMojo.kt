package io.github.jubasse.seampact.maven

import io.github.jubasse.seampact.runner.ALLOW_LOCAL_VARIABLE
import io.github.jubasse.seampact.runner.AppLayout
import io.github.jubasse.seampact.runner.LaunchCommand
import io.github.jubasse.seampact.runner.LaunchSettings
import org.apache.maven.model.Resource
import org.apache.maven.plugins.annotations.LifecyclePhase
import org.apache.maven.plugins.annotations.Mojo
import org.apache.maven.plugins.annotations.ResolutionScope
import org.eclipse.aether.RepositorySystem
import java.nio.file.Files
import java.nio.file.Path
import javax.inject.Inject

/**
 * The `generate` goal, bound to `generate-sources`: the pinned binary generates each target entry of the app config
 * into its output root (ADR 0015 "Writing files") and writes the app's OpenAPI documents. The spring-boot roots are
 * added to the project's compile sources and their properties files to its resources. The goal skips the binary's
 * `generate` when the stamp of its inputs and outputs is unchanged.
 */
@Mojo(name = "generate", defaultPhase = LifecyclePhase.GENERATE_SOURCES, threadSafe = true, requiresDependencyResolution = ResolutionScope.COMPILE)
public class GenerateMojo @Inject constructor(repositorySystem: RepositorySystem) : SeampactMojo(repositorySystem) {
    override fun execute() {
        val settings = launchSettings()
        val layout = appLayout(settings)
        val installedModules = installedModules()
        val roots = layout.entries.map { Path.of(it.root) }
        val outputs = roots + (layout.documentDirectories + layout.documentFiles).map { Path.of(it) }
        val stamp = GenerateStamp(buildDirectory.resolve(STAMP_FILE))
        val inputsHash = inputsHash(settings, layout, installedModules)

        if (stamp.isCurrent(inputsHash, outputs)) {
            log.info("seampact: inputs and generated files unchanged since the last run; nothing to generate.")
        } else {
            runBinary(settings, LaunchCommand.GENERATE, layout, installedModules)
            stamp.record(inputsHash, outputs)
        }

        // The spring-boot roots only: the binary's other outputs are no Java sources.
        layout.springEntries.map { Path.of(it.root) }.forEach { root ->
            project.addCompileSourceRoot(root.toString())
            project.addResource(generatedResources(root))
        }
    }

    // The properties files the target writes (`frameworkDocs: off`) go on the classpath; the sources do not.
    private fun generatedResources(root: Path): Resource = Resource().apply {
        directory = root.toString()
        addInclude(GENERATED_RESOURCES)
    }

    // Every input of a run: the app config as the POM or the file writes it, the `path` source trees, the binary pin,
    // SEAMPACT_ALLOW_LOCAL, the module versions of the compile classpath, where each `maven` bundle is served from and
    // the plugin's code.
    private fun inputsHash(settings: LaunchSettings, layout: AppLayout, installedModules: Map<String, String>): String {
        val inputs = GenerateStamp.Inputs()
        inputs.code("code", pluginCodeArtefacts())
        inputs.text("dsl", settings.dslTree)
        inputs.text("file", if (Files.isRegularFile(configFile)) Files.readString(configFile) else null)
        inputs.trees("pathSources", layout.pathSources.map { Path.of(it) })
        inputs.text("binaryVersion", settings.binary.version)
        inputs.text("binarySha256ByClassifier", settings.binary.sha256ByClassifier.toSortedMap().entries.joinToString(",") { "${it.key}=${it.value}" })
        inputs.text("binaryPath", settings.binary.path)
        inputs.text("binarySha256", settings.binary.sha256)
        inputs.text("allowLocal", settings.environment[ALLOW_LOCAL_VARIABLE])
        inputs.text("installedModules", installedModules.entries.joinToString(",") { "${it.key}=${it.value}" })
        inputs.text("bundleOrigins", bundleOrigins(layout).joinToString(","))

        return inputs.hash()
    }

    private companion object {
        const val STAMP_FILE = "seampact/generate.stamp"
        const val GENERATED_RESOURCES = "*.properties"
    }
}
