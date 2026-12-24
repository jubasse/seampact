// seampact-runner (ADR 0010, ADR 0011): what both JVM build plugins share. It launches the pinned seampact binary,
// reads the app's layout from it and unpacks the Maven bundles it is handed.

import org.jetbrains.kotlin.gradle.dsl.KotlinVersion

plugins {
    id("seampact.library-module")
    alias(libs.plugins.kotlin.jvm)
    // The reference app both plugins' tests build.
    `java-test-fixtures`
}

description = "The run the seampact Gradle and Maven plugins share: the pinned seampact binary, the app layout and Maven bundles."

// The compiler binaries both plugins pin: `-PseampactBinarySums=<SHA256SUMS>` of the release
// `-PseampactCompilerVersion=<version>`. Without them the jar embeds no pin, and a build needs a binary override.
val binarySums: String? = providers.gradleProperty("seampactBinarySums").orNull
val compilerVersion: String? = providers.gradleProperty("seampactCompilerVersion").orNull

// The pin writer runs at build time on the module's own `BinaryPins`, so the jar holds the same bytes it reads.
val pins: SourceSet = sourceSets.create("pins")

dependencies {
    implementation(libs.kotlinx.serialization.json)
    testFixturesImplementation(libs.kotlinx.serialization.json)
    testImplementation(platform(libs.junit.bom))
    testImplementation(libs.junit.jupiter)
    testImplementation(kotlin("test"))
    testRuntimeOnly(libs.junit.platform.launcher)

    // The classes alone: the module's resources hold the pins this source set writes.
    "pinsImplementation"(sourceSets.main.get().output.classesDirs)
}

kotlin {
    explicitApi()
    compilerOptions {
        allWarningsAsErrors = true
        // The Gradle plugin loads this module on the Kotlin its lowest supported Gradle embeds (8.14: Kotlin 2.0).
        apiVersion = KotlinVersion.KOTLIN_2_0
        languageVersion = KotlinVersion.KOTLIN_2_0
        freeCompilerArgs.add("-Xsuppress-version-warnings")
    }
}

val generatedResources = layout.buildDirectory.dir("generated/runner-resources")

val binaryPinsFile = generatedResources.map { it.file("seampact-binaries.properties") }

// An unpinned build after a pinned one: the skipped writer would leave the previous pin in the jar.
val removeBinaryPins = tasks.register<Delete>("removeBinaryPins") {
    description = "Deletes the seampact-binaries.properties of a previous pinned build when the build names no SHA256SUMS."
    val pinnedBuild = binarySums != null
    onlyIf("no release SHA256SUMS is named") { !pinnedBuild }
    delete(binaryPinsFile)
}

val writeBinaryPins = tasks.register<JavaExec>("writeBinaryPins") {
    description = "Writes seampact-binaries.properties from the release SHA256SUMS the build names."
    classpath = pins.runtimeClasspath
    mainClass = "io.github.jubasse.seampact.runner.pins.WriteBinaryPinsKt"
    val output = binaryPinsFile
    // Local copies: the actions must not capture the script, which the configuration cache cannot store.
    val sumsFile = binarySums
    val pinnedVersion = compilerVersion.orEmpty()
    outputs.file(output)
    if (sumsFile != null) inputs.file(sumsFile)
    inputs.property("compilerVersion", pinnedVersion)
    onlyIf("a release SHA256SUMS is named") { sumsFile != null }
    argumentProviders.add(CommandLineArgumentProvider { listOf(pinnedVersion, sumsFile.orEmpty(), output.get().asFile.absolutePath) })
    dependsOn(removeBinaryPins)
}

// The version the generated header names: the run's, the same for both plugins.
val writeRunnerVersion = tasks.register<WriteProperties>("writeRunnerVersion") {
    destinationFile = generatedResources.map { it.file("io/github/jubasse/seampact/runner/seampact-runner.properties") }
    property("version", project.version.toString())
}

sourceSets.main {
    resources.srcDir(files(generatedResources).builtBy(writeBinaryPins, writeRunnerVersion))
}

tasks.test {
    useJUnitPlatform()
    val repositoryRoot = rootProject.projectDir.parentFile
    systemProperty("seampact.repositoryRoot", repositoryRoot.absolutePath)
    inputs.file(repositoryRoot.resolve("packages/tools/binary/scripts/binary-names.mjs"))
    inputs.file(repositoryRoot.resolve("packages/core/spec/vectors/bundle/vectors.json"))
    // The binary cache refuses a directory others may write above it, such as /tmp.
    val testTemporaryDirectory = layout.buildDirectory.dir("tmp/test-temporary").get().asFile
    systemProperty("java.io.tmpdir", testTemporaryDirectory.absolutePath)
    doFirst { testTemporaryDirectory.mkdirs() }
    systemProperty("seampact.binaryPinExpected", (binarySums != null).toString())
}
