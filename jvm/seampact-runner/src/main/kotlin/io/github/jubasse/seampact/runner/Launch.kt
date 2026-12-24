package io.github.jubasse.seampact.runner

import io.github.jubasse.seampact.runner.binary.BinaryFailure
import io.github.jubasse.seampact.runner.binary.BinaryFailureCode
import io.github.jubasse.seampact.runner.binary.BinaryInstall
import io.github.jubasse.seampact.runner.binary.BinaryInstaller
import io.github.jubasse.seampact.runner.binary.BinaryOutput
import io.github.jubasse.seampact.runner.binary.BinaryOverride
import io.github.jubasse.seampact.runner.binary.BinaryPin
import io.github.jubasse.seampact.runner.binary.BinaryPinResolution
import io.github.jubasse.seampact.runner.binary.BinaryPinning
import io.github.jubasse.seampact.runner.binary.BinaryPins
import io.github.jubasse.seampact.runner.binary.BinaryPinsRead
import io.github.jubasse.seampact.runner.binary.BinaryRun
import io.github.jubasse.seampact.runner.binary.BinaryRunner
import io.github.jubasse.seampact.runner.binary.HostPlatform
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.exists
import kotlin.io.path.writeText

/** The app config file of an app directory. */
public const val CONFIG_FILE_NAME: String = "seampact.config.yaml"

/** The commands of the binary a build plugin runs. */
public enum class LaunchCommand(public val command: String) {
    LAYOUT("layout"),
    GENERATE("generate"),
    CHECK("check"),
}

/**
 * What one launch reads from its build. [dslTree] is the app config the build file writes, as JSON, named [dslName] in
 * problems; null runs on the `seampact.config.yaml` of [appDirectory]. [temporaryDirectory] is the build's own, where
 * the binary reads that JSON during the run. [environment] reaches the binary whole.
 */
public class LaunchSettings(
    public val buildTool: BuildTool,
    public val appDirectory: Path,
    public val dslTree: String?,
    public val dslName: String,
    public val binary: BinarySettings,
    public val binaryCacheDirectory: Path,
    public val temporaryDirectory: Path,
    public val environment: Map<String, String>,
    public val resolveBinaryArtefact: (BinaryPin.Artifact) -> Path,
)

/**
 * What only the build knows of one run, handed to the binary as options: the version of each [installedModules]
 * coordinate the compile classpath resolves, the [bundleDirectories] it unpacked, by source, and for a check the
 * [buildDirectory], whose missing files are not drift.
 */
public class RunArguments(
    public val installedModules: Map<String, String> = emptyMap(),
    public val bundleDirectories: Map<String, Path> = emptyMap(),
    public val buildDirectory: Path? = null,
) {
    internal fun toOptions(): List<String> = buildList {
        for ((coordinates, version) in installedModules.toSortedMap()) addAll(listOf("--installed", "$coordinates=$version"))
        for ((source, directory) in bundleDirectories.toSortedMap()) addAll(listOf("--bundle-directory", "$source=${directory.toAbsolutePath()}"))
        if (buildDirectory != null) addAll(listOf("--build-directory", buildDirectory.toAbsolutePath().toString()))
    }
}

/** The outcome of [launch]. */
public sealed interface LaunchOutcome {
    /** The binary ran and printed its own lines; [status] is its exit code. */
    public data class Exited(val status: Int) : LaunchOutcome

    /** The launcher's own refusal; nothing ran. */
    public data class Refused(val code: String, val message: String, val fix: String) : LaunchOutcome {
        /** The one line a build prints, in the binary's own format. */
        public val text: String get() = "$code: $message Fix: $fix"
    }
}

/** The line a build fails with when the binary exits with [status]; the binary printed the reason itself. */
public fun exitText(command: LaunchCommand, status: Int): String = "seampact ${command.command} exited with status $status."

/** The text a build fails with after a launch of [command], null when it succeeded. */
public fun LaunchOutcome.failureText(command: LaunchCommand): String? = when (this) {
    is LaunchOutcome.Refused -> text
    is LaunchOutcome.Exited -> if (status == 0) null else exitText(command, status)
}

/**
 * Runs the pinned seampact binary on the app: the launcher holds no generation logic, so what the binary prints goes
 * to [output] and its exit code comes back, both unchanged.
 */
public fun launch(
    settings: LaunchSettings,
    command: LaunchCommand,
    output: BinaryOutput,
    runArguments: RunArguments = RunArguments(),
): LaunchOutcome {
    val appDirectory = settings.appDirectory.toAbsolutePath().normalize()
    val configFile = appDirectory.resolve(CONFIG_FILE_NAME)
    if (settings.dslTree != null && configFile.exists()) return configBesideDsl(configFile, settings.dslName)

    val pin = when (val resolution = launchedPin(settings.binary)) {
        is BinaryPinResolution.Pinned -> resolution.pin
        is BinaryPinResolution.Refused -> return refusedBy(resolution.failure)
    }
    val installed = when (val install = installPinned(pin, settings)) {
        is BinaryInstall.Installed -> install.binary
        is BinaryInstall.Refused -> return refusedBy(install.failure)
    }

    fun run(configArguments: List<String>): LaunchOutcome {
        val arguments = listOf(command.command) + configArguments + runArguments.toOptions()

        return when (val run = BinaryRunner.run(installed, arguments, appDirectory, settings.environment, output)) {
            is BinaryRun.Exited -> LaunchOutcome.Exited(run.status)
            is BinaryRun.Refused -> refusedBy(run.failure)
        }
    }

    val dslTree = settings.dslTree ?: return run(listOf("--config", configFile.toString()))

    return withDslConfig(settings.temporaryDirectory, dslTree) { dslConfig ->
        run(listOf("--config", dslConfig.toString(), "--app-directory", appDirectory.toString(), "--config-name", settings.dslName))
    }
}

/** The binary the build launches, from the pins this jar embeds and the build file's override, on [host]. */
public fun launchedPin(settings: BinarySettings, host: HostPlatform = HostPlatform.current()): BinaryPinResolution {
    contradictionIn(settings)?.let { return BinaryPinResolution.Refused(it) }

    val path = settings.path
    val version = settings.version
    val override = when {
        path != null -> BinaryOverride.LocalPath(Path.of(path), settings.sha256)
        version != null -> BinaryOverride.Version(version, settings.sha256ByClassifier)
        else -> null
    }
    if (override != null) return BinaryPinning.pin(null, override, host)

    return when (val embedded = launcherPins()) {
        null -> BinaryPinning.pin(null, null, host)
        is BinaryPinsRead.Read -> BinaryPinning.pin(embedded.pins, null, host)
        is BinaryPinsRead.Refused -> BinaryPinResolution.Refused(embedded.failure)
    }
}

private const val DSL_CONFIG_PREFIX = "seampact-dsl-"
private const val DSL_CONFIG_SUFFIX = ".json"

private fun launcherPins(): BinaryPinsRead? =
    BuildTool::class.java.getResourceAsStream("/${BinaryPins.RESOURCE_NAME}")
        ?.use { it.readBytes().decodeToString() }
        ?.let(BinaryPins::readProperties)

private fun contradictionIn(settings: BinarySettings): BinaryFailure? {
    val reason = when {
        settings.path != null && settings.version != null -> "sets both `path` and `version`; the override is one or the other."
        settings.sha256 != null && settings.path == null -> "sets `sha256` without `path`; `sha256` is the hash of your own build at `path`."
        settings.sha256ByClassifier.isNotEmpty() && settings.version == null ->
            "sets `sha256ByClassifier` without `version`; they are the hashes of that release."
        else -> return null
    }

    return BinaryFailure(
        BinaryFailureCode.PIN_INVALID,
        "The binary override $reason",
        "Give `version` with `sha256ByClassifier`, or `path` with `sha256`.",
    )
}

private fun installPinned(pin: BinaryPin, settings: LaunchSettings): BinaryInstall {
    val resolved = when (pin) {
        is BinaryPin.LocalFile -> pin.path
        is BinaryPin.Artifact -> try {
            settings.resolveBinaryArtefact(pin)
        } catch (unresolved: ArtefactUnresolvedException) {
            return BinaryInstall.Refused(artefactUnresolved(pin, unresolved, settings.buildTool))
        }
    }

    return BinaryInstaller.install(resolved, pin, settings.binaryCacheDirectory, settings.buildTool.binaryCacheSetting)
}

private fun artefactUnresolved(pin: BinaryPin.Artifact, unresolved: ArtefactUnresolvedException, buildTool: BuildTool) = BinaryFailure(
    BinaryFailureCode.ARTEFACT_UNRESOLVED,
    "The build's repositories do not resolve the seampact binary ${pin.coordinates}: ${unresolved.message}",
    buildTool.unresolvedBinaryFix,
)

// The DSL's config lives only as long as the run.
private fun withDslConfig(temporaryDirectory: Path, dslTree: String, run: (Path) -> LaunchOutcome): LaunchOutcome {
    val directory = Files.createDirectories(temporaryDirectory.toAbsolutePath())
    val dslConfig = Files.createTempFile(directory, DSL_CONFIG_PREFIX, DSL_CONFIG_SUFFIX)

    try {
        dslConfig.writeText(dslTree)

        return run(dslConfig)
    } finally {
        Files.deleteIfExists(dslConfig)
    }
}

internal fun refusedBy(failure: BinaryFailure) = LaunchOutcome.Refused(failure.code.code, failure.message, failure.fix)

private fun configBesideDsl(configFile: Path, dslName: String) = LaunchOutcome.Refused(
    "config.file.beside-dsl",
    "The app has two configs: $configFile and the $dslName block; one app has one source.",
    "Keep one: remove $CONFIG_FILE_NAME, or move its keys into the $dslName block and remove the file.",
)
