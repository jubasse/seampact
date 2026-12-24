// The Gradle plugin `io.github.jubasse.seampact` (ADR 0010, ADR 0011): the `seampact { }` DSL, `seampactGenerate`
// wired into the main Java sources and `seampactCheck` wired into `check`.
package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.ALLOW_LOCAL_VARIABLE
import io.github.jubasse.seampact.runner.AppLayout
import io.github.jubasse.seampact.runner.ArtefactUnresolvedException
import io.github.jubasse.seampact.runner.BinarySettings
import io.github.jubasse.seampact.runner.CONFIG_FILE_NAME
import io.github.jubasse.seampact.runner.InstalledModule
import io.github.jubasse.seampact.runner.binary.BinaryPin
import io.github.jubasse.seampact.runner.binary.BinaryPinResolution
import io.github.jubasse.seampact.runner.launchedPin
import io.github.jubasse.seampact.runner.runnerVersion
import org.gradle.api.Plugin
import org.gradle.api.Project
import org.gradle.api.artifacts.Configuration
import org.gradle.api.provider.Provider
import org.gradle.api.tasks.SourceSetContainer
import org.gradle.api.tasks.TaskProvider
import org.gradle.language.jvm.tasks.ProcessResources
import java.nio.file.Path

/**
 * Applies seampact to a project: the app is the project directory, its config `seampact.config.yaml` or the
 * `seampact { }` block. The pinned binary is resolved at configuration time and asked for the app's layout (the output
 * roots, the sources to read or resolve); a problem it finds is kept for the seampact tasks, so no other task fails.
 */
public class SeampactPlugin : Plugin<Project> {
    override fun apply(project: Project) {
        val extension = project.extensions.create(SeampactExtension.NAME, SeampactExtension::class.java)
        val dslTree: Provider<String> = project.provider { extension.configTree()?.toString() }
        val appDirectory = project.layout.projectDirectory.asFile.absolutePath
        val gradleUserHome = project.gradle.gradleUserHomeDir.toPath()
        val seampactCache = gradleUserHome.resolve(CACHE_DIRECTORY)
        val userHomeCache = gradleUserHome.resolve(MODULE_CACHE_DIRECTORY).toAbsolutePath().normalize().toString()
        val moduleCacheRoots: Provider<List<String>> = project.providers.environmentVariable(READ_ONLY_CACHE_VARIABLE)
            .map { listOf(userHomeCache, Path.of(it).resolve(MODULE_CACHE_DIRECTORY).toAbsolutePath().normalize().toString()) }
            .orElse(listOf(userHomeCache))

        val binaryCache = seampactCache.resolve(BINARY_CACHE).toString()
        val temporaryDirectory = project.layout.buildDirectory.dir(TEMPORARY_DIRECTORY).map { it.asFile.absolutePath }

        // Created when the first task is configured, after the build file set the DSL and its repositories.
        val binaryArtefact by lazy { binaryConfiguration(project, extension) }
        val layoutRead by lazy {
            project.providers.of(AppLayoutSource::class.java) { source ->
                source.parameters.appDirectory.set(appDirectory)
                source.parameters.dslTree.set(dslTree)
                source.parameters.binaryVersion.set(extension.binary.version)
                source.parameters.binarySha256ByClassifier.set(extension.binary.sha256ByClassifier)
                source.parameters.binaryPath.set(extension.binary.path.map { it.asFile.absolutePath })
                source.parameters.binarySha256.set(extension.binary.sha256)
                source.parameters.binaryCacheDirectory.set(binaryCache)
                source.parameters.temporaryDirectory.set(temporaryDirectory)
                binaryArtefact.forEach { source.parameters.setResolved(it) }
            }
        }
        val layout: Provider<AppLayout> = project.provider { layoutRead.get().layout }
        val mavenBundles by lazy { layout.get().mavenSources.values.distinct().let { if (it.isEmpty()) emptyList() else bundleConfiguration(project, it) } }
        // A lenient view for the origin input: a resolution failure is reported by the task, with its source.
        val mavenBundleViews by lazy { mavenBundles.map { configuration -> configuration.incoming.artifactView { it.isLenient = true }.files } }

        fun SeampactTask.readApp() {
            group = TASK_GROUP
            configFile.from(project.layout.projectDirectory.file(CONFIG_FILE_NAME))
            this.dslTree.set(dslTree)
            pathSources.from(layout.map { it.pathSources })
            allowLocalVariable.set(project.providers.environmentVariable(ALLOW_LOCAL_VARIABLE))
            binaryVersion.set(extension.binary.version)
            binarySha256ByClassifier.set(extension.binary.sha256ByClassifier)
            binarySha256.set(extension.binary.sha256)
            binaryPath.set(extension.binary.path.map { it.asFile.absolutePath })
            this.appDirectory.set(appDirectory)
            this.layoutRead.set(layoutRead)
            binaryCacheDirectory.set(binaryCache)
            this.temporaryDirectory.set(temporaryDirectory)
            this.binaryArtefact.from(binaryArtefact)
            this.mavenBundles.from(mavenBundles)
            this.moduleCacheRoots.set(moduleCacheRoots)
            mavenBundleOrigins.set(
                project.files(mavenBundleViews).elements.zip(moduleCacheRoots) { files, roots ->
                    bundleOrigins(files.map { it.asFile.toPath() }.toSet(), roots.map { Path.of(it) })
                },
            )
        }

        val generate = project.tasks.register(GENERATE_TASK, SeampactGenerateTask::class.java) { task ->
            task.description = "Generates the seampact target entries of the app config, the spring-boot ones as main Java sources."
            task.readApp()
            // In one build, the check compares the files on disk before a generate rewrites them.
            task.mustRunAfter(CHECK_TASK)
            task.entryRoots.from(layout.map { read -> read.entries.map { it.root } })
            task.documentFiles.from(layout.map { it.documentFiles })
            task.documentDirectories.from(layout.map { it.documentDirectories })
        }
        val check = project.tasks.register(CHECK_TASK, SeampactCheckTask::class.java) { task ->
            task.description = "Checks the pinned bundles and that the generated files and documents match what seampactGenerate writes."
            task.readApp()
            task.buildDirectory.set(project.layout.buildDirectory.map { it.asFile.absolutePath })
        }

        project.pluginManager.withPlugin(JAVA_PLUGIN) { wireIntoJava(project, layout, generate, check) }
    }

    private fun wireIntoJava(project: Project, layout: Provider<AppLayout>, generate: TaskProvider<SeampactGenerateTask>, check: TaskProvider<SeampactCheckTask>) {
        val sourceSets = project.extensions.getByType(SourceSetContainer::class.java)
        // The spring-boot roots only: the task's other outputs are no Java sources.
        val springRoots = project.files(layout.map { read -> read.springEntries.map { it.root } }).builtBy(generate)
        sourceSets.named(MAIN_SOURCE_SET) { it.java.srcDir(springRoots) }

        // The runtime the generated code imports, at this plugin's version (ADR 0025); the binary checks the
        // version the classpath resolves, which a platform or a forced version can move.
        val runtime = layout.map { appLayout ->
            if (appLayout.springEntries.isEmpty()) emptyList() else listOf(project.dependencies.create("${InstalledModule.SPRING_RUNTIME.coordinates}:${runnerVersion()}"))
        }
        project.configurations.named(IMPLEMENTATION) { it.dependencies.addAllLater(runtime) }

        // The properties files the target writes (`frameworkDocs: off`) go on the classpath; the sources do not.
        project.tasks.named(PROCESS_RESOURCES_TASK, ProcessResources::class.java) { task ->
            task.from(springRoots) { it.include(GENERATED_RESOURCES) }
        }

        val installedModules = project.configurations.named(COMPILE_CLASSPATH)
            .flatMap { it.incoming.resolutionResult.rootComponent }
            .map(::installedModulesIn)
        listOf(generate, check).forEach { task -> task.configure { it.installedModules.set(installedModules) } }

        project.tasks.named(CHECK_LIFECYCLE_TASK) { it.dependsOn(check) }
    }

    // The value source gets a path, not the configuration: an artefact the repositories do not hold is a problem of the
    // seampact tasks, not of every task.
    private fun AppLayoutSource.Parameters.setResolved(artefact: Configuration) {
        try {
            binaryArtefact.set(resolvedSingleFile(artefact).toString())
        } catch (unresolved: ArtefactUnresolvedException) {
            binaryUnresolved.set(unresolved.message)
        }
    }

    // The pinned binary's artefact; nothing to resolve when the pin is the consumer's own build or is refused (the
    // task then reports why).
    private fun binaryConfiguration(project: Project, extension: SeampactExtension): List<Configuration> {
        val binary = extension.binary
        val settings = BinarySettings(binary.version.orNull, binary.sha256ByClassifier.get(), binary.path.orNull?.asFile?.absolutePath, binary.sha256.orNull)
        val pin = (launchedPin(settings) as? BinaryPinResolution.Pinned)?.pin as? BinaryPin.Artifact ?: return emptyList()

        return listOf(detached(project, listOf(pin.coordinates)))
    }

    private fun bundleConfiguration(project: Project, coordinates: List<String>): List<Configuration> =
        listOf(detached(project, coordinates.map(::bundleArtefactNotation)))

    // A detached configuration resolves through the build's own repositories (settings or project), so mirrors,
    // proxies and offline mode apply (ADR 0010 section 8, The JVM channels).
    private fun detached(project: Project, notations: List<String>): Configuration =
        project.configurations.detachedConfiguration(*notations.map(project.dependencies::create).toTypedArray()).apply {
            isTransitive = false
        }

    private companion object {
        const val TASK_GROUP = "seampact"
        const val GENERATE_TASK = "seampactGenerate"
        const val CHECK_TASK = "seampactCheck"
        const val JAVA_PLUGIN = "java"
        const val MAIN_SOURCE_SET = "main"
        const val COMPILE_CLASSPATH = "compileClasspath"
        const val IMPLEMENTATION = "implementation"
        const val PROCESS_RESOURCES_TASK = "processResources"
        const val GENERATED_RESOURCES = "*.properties"
        const val CHECK_LIFECYCLE_TASK = "check"
        const val CACHE_DIRECTORY = "caches/seampact"
        const val TEMPORARY_DIRECTORY = "tmp/seampact"
        const val BINARY_CACHE = "binaries"
        const val MODULE_CACHE_DIRECTORY = "caches/modules-2"
        const val READ_ONLY_CACHE_VARIABLE = "GRADLE_RO_DEP_CACHE"
    }
}
