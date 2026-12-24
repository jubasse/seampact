package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.ALLOW_LOCAL_VARIABLE
import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import org.gradle.testkit.runner.BuildResult
import org.gradle.testkit.runner.GradleRunner
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.exists
import kotlin.io.path.readLines
import kotlin.io.path.writeText

/**
 * A throwaway Spring Boot app built by TestKit with the plugin under test. The pinned binary is a stub script: it
 * prints the layout the test writes, logs how it is launched and copies the test's tree on `generate`, so no release
 * is needed.
 */
internal class SampleApp(val directory: Path) {
    val stubBinary: Path = directory.resolve("stub-seampact")
    val stubMarker: Path = directory.resolve("stub-ran")

    init {
        write("contract/api.yaml", "api: { name: tasks }")
        ReferenceApp.writeLaunchedStub(stubBinary, stubMarker)
        writeLayout()
        writeGenerated("$SERVER_ROOT/com/example/GeneratedEndpoints.java", "package com.example;\n\npublic interface GeneratedEndpoints {\n}")

        write(
            "settings.gradle.kts",
            """
            rootProject.name = "sample-app"
            buildCache { local { directory = file("build-cache") } }
            """,
        )
        writeBuildScript("")
    }

    /**
     * Writes the layout the stub prints: each entry of [entries], id to target, under [outDirectory]. The sources are
     * [mavenSources], or the app's `contract` directory without any. Relative paths are of the app directory.
     */
    fun writeLayout(
        entries: Map<String, String> = mapOf("server" to "spring-boot"),
        outDirectory: String = OUT_DIRECTORY,
        mavenSources: Map<String, String> = emptyMap(),
        documentFiles: List<String> = emptyList(),
        documentDirectories: List<String> = emptyList(),
        allowLocal: Boolean = true,
        format: String = LAYOUT_FORMAT,
    ) {
        val layout: JsonObject = buildJsonObject {
            put("format", format)
            put("outDir", absolute(outDirectory))
            put("allowLocal", allowLocal)
            putJsonArray("entries") {
                entries.forEach { (id, use) ->
                    addJsonObject {
                        put("id", id)
                        put("use", use)
                        put("root", absolute("$outDirectory/$id"))
                    }
                }
            }
            putJsonArray("sources") {
                if (mavenSources.isEmpty()) {
                    addJsonObject {
                        put("name", "contract")
                        put("path", absolute("contract"))
                    }
                }
                mavenSources.forEach { (name, coordinates) ->
                    addJsonObject {
                        put("name", name)
                        put("maven", coordinates)
                    }
                }
            }
            putJsonObject("documents") {
                putJsonArray("files") { documentFiles.forEach { add(absolute(it)) } }
                putJsonArray("directories") { documentDirectories.forEach { add(absolute(it)) } }
            }
        }

        ReferenceApp.layoutFileOf(stubMarker).writeText(layout.toString())
    }

    private fun absolute(relativePath: String): String = directory.resolve(relativePath).toAbsolutePath().toString()

    /** Adds a file to the tree the stub copies into the app directory on `generate`. */
    fun writeGenerated(relativePath: String, text: String) {
        ReferenceApp.writeFile(ReferenceApp.generatedTreeOf(stubMarker), relativePath, text)
    }

    /** What the stub logged so far, its `layout` runs aside: one line per run, the command and its arguments. */
    fun launchedRuns(): List<String> =
        if (stubMarker.exists()) stubMarker.readLines().filterNot { it.startsWith("$LAYOUT_COMMAND ") } else emptyList()

    /**
     * Writes the build file, with [seampactBlock] after the plugin's setup, [extraDependencies] in `dependencies` and
     * [extraRepositories] before the others.
     */
    fun writeBuildScript(seampactBlock: String, extraDependencies: String = "", extraRepositories: String = "") {
        val classpath = System.getProperty("seampact.sampleAppClasspath").split(java.io.File.pathSeparator)
            .joinToString(", ") { "\"${it.replace("\\", "/")}\"" }
        write("build.gradle.kts", buildScript(classpath, seampactBlock, extraDependencies, extraRepositories))
    }

    /** Writes the app's `seampact.config.yaml` and a build file that pins the stub, with [extraDependencies]. */
    fun writeFileConfigApp(extraDependencies: String = "") {
        write("seampact.config.yaml", CONFIG)
        writeBuildScript("seampact {\n${stubBinaryBlock()}\n}", extraDependencies)
    }

    // The seampact modules, seampact-spring-runtime among them, come from the root build's file repository.
    private fun buildScript(classpath: String, seampactBlock: String, extraDependencies: String, extraRepositories: String): String =
        """
        plugins {
            java
            id("io.github.jubasse.seampact")
        }

        repositories {
            $extraRepositories
            maven {
                url = uri("${Path.of(System.getProperty("seampact.testRepository")).toUri()}")
                content { includeGroup("io.github.jubasse") }
            }
            mavenCentral()
        }

        dependencies {
            implementation(platform("org.springframework.boot:spring-boot-dependencies:${System.getProperty("seampact.springBootVersion")}"))
            implementation("org.springframework.boot:spring-boot-starter-webmvc")
            implementation("org.springframework.boot:spring-boot-starter-validation")
            implementation(files($classpath))
            $extraDependencies
        }

        $seampactBlock
        """.trimIndent()

    fun write(relativePath: String, text: String) {
        ReferenceApp.writeFile(directory, relativePath, text)
    }

    /** The `binary { }` block that pins the stub binary by its hash. */
    fun stubBinaryBlock(sha256: String = sha256Of(stubBinary)): String =
        """
        binary {
            path = file("stub-seampact")
            sha256 = "$sha256"
        }
        """

    fun run(vararg arguments: String, environment: Map<String, String> = emptyMap()): BuildResult =
        runner(arguments, environment).build()

    fun fail(vararg arguments: String, environment: Map<String, String> = emptyMap()): BuildResult =
        runner(arguments, environment).buildAndFail()

    private fun runner(arguments: Array<out String>, environment: Map<String, String>): GradleRunner {
        writeRetryKeysIntoTestKitHome()

        val runner = GradleRunner.create()
            .withProjectDir(directory.toFile())
            .withPluginClasspath()
            .withTestKitDir(Path.of(System.getProperty("seampact.testKitDirectory")).toFile())
            .withArguments(*arguments, "--stacktrace")
            .withEnvironment(System.getenv().filterKeys { it != ALLOW_LOCAL_VARIABLE } + environment)
            .forwardOutput()
        val gradleVersion = System.getProperty("seampact.testGradle")

        return if (gradleVersion == null) runner else runner.withGradleVersion(gradleVersion)
    }

    // The TestKit Gradle user home is not the runner's, so it gets the repository's retry keys itself.
    private fun writeRetryKeysIntoTestKitHome() {
        val testKitDirectory = Path.of(System.getProperty("seampact.testKitDirectory"))
        val propertiesFile = testKitDirectory.resolve("gradle.properties")

        Files.createDirectories(testKitDirectory)
        val retryLines = Files.readAllLines(REPOSITORY_PROPERTIES).filter { it.startsWith(RETRY_KEY_PREFIX) }

        check(retryLines.isNotEmpty()) { "No retry keys found in $REPOSITORY_PROPERTIES" }
        Files.write(propertiesFile, retryLines)
    }

    companion object {
        // Gradle runs tests from the project directory, so the shared properties file is one level up.
        private val REPOSITORY_PROPERTIES: Path = Path.of("..", "gradle.properties")

        private const val RETRY_KEY_PREFIX = "systemProp.org.gradle.internal.repository."
        private const val LAYOUT_FORMAT = "seampact-layout/1"
        private const val LAYOUT_COMMAND = "layout"

        const val OUT_DIRECTORY = "build/generated/seampact"
        const val SERVER_ROOT = "$OUT_DIRECTORY/server"

        const val CONFIG = """
            outDir: $OUT_DIRECTORY
            openapi: none
            sources:
              contract: { path: contract }
            targets:
              - { id: server, use: spring-boot, api: tasks, options: { package: com.example.tasks.api } }
            """

        fun sha256Of(file: Path): String = ReferenceApp.sha256Of(file)
    }
}
