package io.github.jubasse.seampact.maven

import io.github.jubasse.seampact.runner.AppLayout
import io.github.jubasse.seampact.runner.BuildLogOutput
import io.github.jubasse.seampact.runner.BuildTool
import io.github.jubasse.seampact.runner.CONFIG_FILE_NAME
import io.github.jubasse.seampact.runner.InstalledModule
import io.github.jubasse.seampact.runner.LaunchCommand
import io.github.jubasse.seampact.runner.LaunchSettings
import io.github.jubasse.seampact.runner.failureText
import io.github.jubasse.seampact.runner.readAppLayout
import io.github.jubasse.seampact.runner.runApp
import org.apache.maven.execution.MavenSession
import org.apache.maven.plugin.AbstractMojo
import org.apache.maven.plugin.MojoExecution
import org.apache.maven.plugin.MojoFailureException
import org.apache.maven.plugin.PluginParameterExpressionEvaluator
import org.apache.maven.plugins.annotations.Parameter
import org.apache.maven.project.MavenProject
import org.codehaus.plexus.configuration.PlexusConfiguration
import org.eclipse.aether.RepositorySystem
import java.nio.file.Path

/**
 * What the `generate` and `check` goals hand the binary: the app config, from `seampact.config.yaml` or the app-config
 * keys of the plugin's `<configuration>` (A42, converted by [ConfigurationConverter]), the `<binary>` pin override, the
 * build's environment and the module versions the compile classpath resolves. Bundles and the binary are resolved
 * through Resolver with the project's repositories.
 */
public abstract class SeampactMojo(private val repositorySystem: RepositorySystem) : AbstractMojo() {
    @field:Parameter(defaultValue = "\${project}", readonly = true, required = true)
    protected lateinit var project: MavenProject

    @field:Parameter(defaultValue = "\${session}", readonly = true, required = true)
    private lateinit var session: MavenSession

    @field:Parameter(defaultValue = "\${mojoExecution}", readonly = true, required = true)
    private lateinit var mojoExecution: MojoExecution

    // The app config's keys (`app.schema.json`), each one element of `<configuration>`.
    @field:Parameter
    private var allowLocal: PlexusConfiguration? = null

    @field:Parameter
    private var outDir: PlexusConfiguration? = null

    @field:Parameter
    private var sources: PlexusConfiguration? = null

    @field:Parameter
    private var targets: PlexusConfiguration? = null

    @field:Parameter
    private var openapi: PlexusConfiguration? = null

    @field:Parameter
    private var checks: PlexusConfiguration? = null

    @field:Parameter
    private var warnings: PlexusConfiguration? = null

    @field:Parameter
    private var diff: PlexusConfiguration? = null

    /** The compiler binary pin override: `<version>` with `<sha256ByClassifier>`, or `<path>` with `<sha256>`. */
    @field:Parameter
    private var binary: PlexusConfiguration? = null

    protected val buildDirectory: Path get() = Path.of(project.build.directory)

    private val appDirectory: Path get() = project.basedir.toPath().toAbsolutePath().normalize()

    private val artefacts: ResolverArtefacts by lazy {
        ResolverArtefacts(repositorySystem, session.repositorySession, project.remoteProjectRepositories)
    }

    /** What one launch reads, or a [MojoFailureException] naming every element of the POM that does not convert. */
    protected fun launchSettings(): LaunchSettings {
        val evaluate = expressionEvaluator()
        val dslTree = when (val converted = ConfigurationConverter(ConfigurationConverter.appSchema, evaluate).convert(appConfigElements())) {
            is ConversionOutcome.Refused -> throw refused(converted.problems)
            is ConversionOutcome.Converted -> if (converted.tree.isEmpty()) null else converted.tree.toString()
        }
        val binarySettings = when (val read = BinaryElement.read(binary, evaluate, appDirectory)) {
            is BinaryElementRead.Refused -> throw refused(read.problems)
            is BinaryElementRead.Read -> read.settings
        }

        return LaunchSettings(
            buildTool = MAVEN_BUILD_TOOL,
            appDirectory = appDirectory,
            dslTree = dslTree,
            dslName = DSL_NAME,
            binary = binarySettings,
            binaryCacheDirectory = Path.of(System.getProperty(USER_HOME), MAVEN_USER_DIRECTORY, CACHE_DIRECTORY, BINARY_CACHE),
            temporaryDirectory = buildDirectory.resolve(TEMPORARY_DIRECTORY),
            environment = System.getenv(),
            resolveBinaryArtefact = artefacts::resolveBinary,
        )
    }

    /** The app's layout as the binary prints it, or a [MojoFailureException] with the reason it is not read. */
    protected fun appLayout(settings: LaunchSettings): AppLayout {
        val read = readAppLayout(settings)
        read.problem?.let { throw MojoFailureException(it) }

        return read.layout
    }

    /** The version of each [InstalledModule] the project's compile classpath resolves, by coordinates. */
    protected fun installedModules(): Map<String, String> {
        val modules = InstalledModule.entries.associateBy { it.coordinates }

        return project.artifacts
            .mapNotNull { artefact -> modules["${artefact.groupId}:${artefact.artifactId}"]?.let { it.coordinates to artefact.baseVersion } }
            .toMap()
            .toSortedMap()
    }

    /** Runs the binary's [command] on the app, or fails the build with what stopped it. */
    protected fun runBinary(
        settings: LaunchSettings,
        command: LaunchCommand,
        layout: AppLayout,
        installedModules: Map<String, String>,
        checkedBuildDirectory: Path? = null,
    ) {
        val output = BuildLogOutput(log::info, log::warn, log::error)
        val failure = runApp(settings, command, layout, installedModules, artefacts, output, checkedBuildDirectory).failureText(command)
        output.printStandardError(succeeded = failure == null)
        failure?.let { throw MojoFailureException(it) }
    }

    /** Where each `maven` bundle source is served from, local or remote repository. */
    protected fun bundleOrigins(layout: AppLayout): List<String> = artefacts.origins(layout.mavenSources.values.distinct())

    /** The jars of the plugin's own classpath, as Maven resolved them for this execution. */
    internal fun pluginCodeArtefacts(): List<GenerateStamp.CodeArtefact> {
        val pluginDescriptor = mojoExecution.mojoDescriptor.pluginDescriptor

        return (listOf(pluginDescriptor.pluginArtifact) + pluginDescriptor.artifacts)
            .distinctBy { it.id }
            .map { GenerateStamp.CodeArtefact("${it.groupId}:${it.artifactId}:${it.baseVersion}", it.isSnapshot, it.file?.toPath()) }
    }

    /** The config file the run reads when the POM sets no app-config key. */
    protected val configFile: Path get() = appDirectory.resolve(CONFIG_FILE_NAME)

    private fun refused(problems: List<ShapeProblem>): MojoFailureException =
        MojoFailureException("seampact refused the app config:\n" + problems.joinToString("\n") { it.text })

    private fun appConfigElements(): List<PlexusConfiguration> =
        listOfNotNull(allowLocal, outDir, sources, targets, openapi, checks, warnings, diff)

    // Maven gives a `PlexusConfiguration` parameter its XML as written; `${...}` is evaluated here, as for any other.
    // Null when Maven resolves no value, which the readers refuse by name.
    private fun expressionEvaluator(): (String) -> String? {
        val evaluator = PluginParameterExpressionEvaluator(session, mojoExecution)

        return { text -> if (EXPRESSION_START in text) evaluator.evaluate(text)?.toString() else text }
    }

    internal companion object {
        const val DSL_NAME = "pom.xml seampact-maven-plugin <configuration>"
        private const val EXPRESSION_START = "\${"
        private const val USER_HOME = "user.home"
        private const val MAVEN_USER_DIRECTORY = ".m2"
        private const val CACHE_DIRECTORY = "seampact"
        private const val BINARY_CACHE = "binaries"
        private const val TEMPORARY_DIRECTORY = "seampact"

        /** The Maven plugin as the run's problems and messages name it. */
        val MAVEN_BUILD_TOOL = BuildTool(
            pluginName = "the Maven plugin",
            generateCommand = "mvn generate-sources",
            unresolvedBinaryFix = "Add the repository that holds it to the POM or settings.xml (Maven Central, or your mirror of it), or point `<binary><path>` at your own build with its `<sha256>`.",
            binaryCacheSetting = "the `user.home` system property (the binary cache is `~/.m2/seampact/binaries`)",
            runtimeInstallTemplate = "declare `<dependency><groupId>io.github.jubasse</groupId><artifactId>seampact-spring-runtime</artifactId>" +
                "<version>${BuildTool.VERSION_PLACEHOLDER}</version></dependency>` in the POM's `<dependencies>`",
        )
    }
}
