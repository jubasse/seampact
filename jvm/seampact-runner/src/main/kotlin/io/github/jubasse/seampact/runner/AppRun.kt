package io.github.jubasse.seampact.runner

import io.github.jubasse.seampact.runner.binary.BinaryOutput
import io.github.jubasse.seampact.runner.bundle.BundleArtefactResolver
import io.github.jubasse.seampact.runner.bundle.MavenBundles
import io.github.jubasse.seampact.runner.bundle.unpackMavenBundles
import java.nio.file.Files
import java.nio.file.Path

/** A module of the compile classpath whose version, or absence, the binary checks. */
public enum class InstalledModule(public val group: String, public val module: String) {
    SPRING_BOOT("org.springframework.boot", "spring-boot"),
    SPRING_SECURITY_WEB("org.springframework.security", "spring-security-web"),
    SPRING_SECURITY_CONFIG("org.springframework.security", "spring-security-config"),
    SPRING_RUNTIME("io.github.jubasse", "seampact-spring-runtime"),
    ;

    /** `group:artifact`, as the binary's `--installed` names it. */
    public val coordinates: String get() = "$group:$module"
}

/** The environment variable whose `false` refuses local sources, whatever the config says. */
public const val ALLOW_LOCAL_VARIABLE: String = "SEAMPACT_ALLOW_LOCAL"

private const val FORCED_LOCAL_REFUSAL = "false"
private const val RUN_DIRECTORY_PREFIX = "bundles-"

/**
 * Generates or checks the app: refuses what only the build can tell, unpacks its `maven` bundles for the length of
 * the run, and launches the binary. [installedModules] are the versions the compile classpath resolves, by
 * coordinates; [buildDirectory] is given for a check only.
 */
public fun runApp(
    settings: LaunchSettings,
    command: LaunchCommand,
    layout: AppLayout,
    installedModules: Map<String, String>,
    artefacts: BundleArtefactResolver,
    output: BinaryOutput,
    buildDirectory: Path? = null,
): LaunchOutcome {
    // The binary takes no `--installed` as "not told", and only warns.
    if (installedModules.isEmpty()) layout.springEntries.firstOrNull()?.let { return springBootUnresolved(it) }

    if (layout.mavenSources.isEmpty()) return launch(settings, command, output, RunArguments(installedModules, buildDirectory = buildDirectory))

    val runDirectory = Files.createTempDirectory(Files.createDirectories(settings.temporaryDirectory), RUN_DIRECTORY_PREFIX)
    try {
        return when (val bundles = unpackMavenBundles(layout, localRefusalReason(layout, settings.environment), artefacts, runDirectory)) {
            is MavenBundles.Refused -> LaunchOutcome.Refused(
                bundles.failure.code.code,
                "source '${bundles.source}': ${bundles.failure.message}",
                bundles.failure.fix,
            )
            is MavenBundles.Unpacked -> launch(settings, command, output, RunArguments(installedModules, bundles.directories, buildDirectory))
        }
    } finally {
        runDirectory.toFile().deleteRecursively()
    }
}

// The setting that refuses local sources, null when they are allowed; the environment variable wins.
private fun localRefusalReason(layout: AppLayout, environment: Map<String, String>): String? = when {
    environment[ALLOW_LOCAL_VARIABLE] == FORCED_LOCAL_REFUSAL -> "$ALLOW_LOCAL_VARIABLE=$FORCED_LOCAL_REFUSAL"
    !layout.allowLocal -> "allowLocal: false"
    else -> null
}

private fun springBootUnresolved(entry: EntryLayout) = LaunchOutcome.Refused(
    "framework.version.unresolved",
    "entry '${entry.id}': The compile classpath resolves no ${InstalledModule.SPRING_BOOT.coordinates}, so the spring-boot target cannot check the Spring Boot version it generates for.",
    "Add Spring Boot ${testedSpringBootMajors()} to the app's dependencies (the Spring Boot plugin's starters, or its BOM and spring-boot-starter-webmvc).",
)

private fun testedSpringBootMajors(): String =
    jvmFrameworks().values.single { it.coordinates == InstalledModule.SPRING_BOOT.coordinates }.testedMajors.joinToString(", ")
