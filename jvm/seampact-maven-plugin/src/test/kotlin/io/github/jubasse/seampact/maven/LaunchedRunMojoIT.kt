package io.github.jubasse.seampact.maven

import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.deleteIfExists
import kotlin.io.path.name
import kotlin.io.path.readText
import kotlin.io.path.writeText
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

// What the goals hand the binary (ADR 0010): the POM's config as a file of the build directory, each `maven` bundle
// unpacked for the length of the run, and the binary's refusal as the build's.
class LaunchedRunMojoIT {
    @TempDir
    lateinit var directory: Path

    @Test
    fun handsThePomConfigAndTheUnpackedBundleToTheBinary() {
        val app = appWithBundle(allowLocal = true)

        val handedOver = app.run("verify")
        assertTrue(handedOver.succeeded, handedOver.output)
        val runs = app.stub.launchedRuns()
        val commandRuns = runs.filterNot { it.startsWith(ReferenceApp.STUB_UNPACKED_LINE) }
        assertEquals(listOf("generate", "check"), commandRuns.map { it.substringBefore(' ') })
        assertTrue(commandRuns.all { "--config-name $DSL_NAME" in it && "--bundle-directory contract=" in it }, runs.joinToString("\n"))
        assertEquals(2, runs.count { it.startsWith("${ReferenceApp.STUB_UNPACKED_LINE} contract:") }, runs.joinToString("\n"))
        val config = Json.parseToJsonElement(ReferenceApp.configCopyOf(app.stub.marker).readText()).jsonObject
        assertEquals("${MavenApp.OUT_DIRECTORY}", config.getValue("outDir").jsonPrimitive.content)
        assertEquals(listOf("generate.stamp"), temporaryFiles(), "the config and the bundles handed over are removed")

        app.stub.marker.deleteIfExists()
        app.write("openapi/t.yaml", "openapi: 3.1.0")
        val drifted = app.run("generate-sources")
        assertTrue(drifted.succeeded, drifted.output)
        assertTrue(app.stub.launchedRuns().any { it.startsWith("generate ") }, "a drifted document makes generate run again")

        ReferenceApp.failMarkerOf(app.stub.marker).writeText("")
        val refused = app.run("verify")
        assertFalse(refused.succeeded, "the binary's refusal fails the build")
        assertTrue(ReferenceApp.STUB_REFUSAL_LINE in refused.output, refused.output)
        assertTrue("seampact check exited with status 1." in refused.output, refused.output)
        assertEquals(listOf("generate.stamp"), temporaryFiles(), "what is handed over is removed after a refusal")
    }

    @Test
    fun refusesABundleFromAFileRepositoryWhereLocalSourcesAreRefused() {
        val app = appWithBundle(allowLocal = false)

        val refused = app.run("generate-sources")

        assertFalse(refused.succeeded, "the build fails")
        assertTrue("bundle.source-local" in refused.output && ReferenceApp.VALID_BUNDLE_COORDINATES in refused.output, refused.output)
        assertEquals(emptyList(), app.stub.launchedRuns())
    }

    private fun appWithBundle(allowLocal: Boolean): MavenApp {
        val app = MavenApp(directory)
        val repository = directory.resolve("repository")
        ReferenceApp.publishValidBundle(repository)
        app.stub.writeLayout(
            mavenSources = mapOf("contract" to ReferenceApp.VALID_BUNDLE_COORDINATES),
            documentFiles = listOf("openapi/t.yaml"),
            allowLocal = allowLocal,
        )
        app.writePom(
            """
            ${app.stubBinaryElement()}
            <allowLocal>$allowLocal</allowLocal>
            <outDir>${MavenApp.OUT_DIRECTORY}</outDir>
            <openapi><t>openapi/t.yaml</t></openapi>
            <sources>
              <contract><maven>${ReferenceApp.VALID_BUNDLE_COORDINATES}</maven><integrity>${ReferenceApp.VALID_BUNDLE_INTEGRITY}</integrity></contract>
            </sources>
            """,
            repositories = "<repository><id>bundles</id><url>${repository.toUri()}</url></repository>",
        )

        return app
    }

    // What the build's temporary directory of seampact holds after a run.
    private fun temporaryFiles(): List<String> =
        Files.list(directory.resolve("target/seampact")).use { files -> files.map { it.name }.sorted().toList() }

    private companion object {
        const val DSL_NAME = "pom.xml seampact-maven-plugin <configuration>"
    }
}
