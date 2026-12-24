package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import kotlinx.serialization.json.Json
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.readText
import kotlin.io.path.writeText
import kotlin.test.assertEquals
import kotlin.test.assertTrue

// The DSL and the file are two forms of one app config (A42): the DSL tree is handed to the binary as a JSON file in
// the build's temporary directory, removed after the run, and an app with both forms is refused, naming both.
class FileAndDslConflictTest {
    @TempDir
    lateinit var directory: Path

    private val referenceDsl = """
        outDir = "${SampleApp.OUT_DIRECTORY}"
        openapi { none() }
        source("contract") { path = "contract" }
        target("server") {
            use = "spring-boot"
            api = "tasks"
            options = mapOf("package" to "com.example.tasks.api")
        }
    """

    @Test
    fun handsTheDslTreeToTheBinaryAndRemovesIt() {
        val app = appWithDsl()

        app.run("seampactGenerate")

        val run = app.stub.launchedRuns().single()
        assertTrue("--app-directory ${directory.toRealPath()} --config-name ${SeampactExtension.DSL_NAME}" in run, run)
        assertEquals(Json.parseToJsonElement(EXPECTED_TREE), Json.parseToJsonElement(ReferenceApp.configCopyOf(app.stub.marker).readText()))
        assertEquals(emptyList(), runFilesLeft())
    }

    @Test
    fun removesTheDslConfigAfterARefusedRun() {
        val app = appWithDsl()
        ReferenceApp.failMarkerOf(app.stub.marker).writeText("")

        app.fail("seampactGenerate")

        assertEquals(1, app.stub.launchedRuns().size)
        assertEquals(emptyList(), runFilesLeft())
    }

    @Test
    fun refusesAnAppWithBothAFileAndTheBlock() {
        val app = appWithDsl()
        app.write("seampact.config.yaml", SampleApp.CONFIG)

        val refused = app.fail("seampactGenerate")

        assertTrue("config.file.beside-dsl" in refused.output, refused.output)
        assertEquals(emptyList(), app.stub.launchedRuns())
    }

    private fun appWithDsl(): SampleApp {
        val app = SampleApp(directory)
        app.writeBuildScript("seampact {\n${app.stubBinaryBlock()}\n$referenceDsl\n}")

        return app
    }

    // What the build's temporary directory still holds of the runs.
    private fun runFilesLeft(): List<Path> = Files.list(directory.resolve("build/tmp/seampact")).use { it.toList() }

    private companion object {
        const val EXPECTED_TREE = """
            {
              "outDir": "${SampleApp.OUT_DIRECTORY}",
              "sources": { "contract": { "path": "contract" } },
              "targets": [
                { "id": "server", "use": "spring-boot", "api": "tasks", "options": { "package": "com.example.tasks.api" } }
              ],
              "openapi": "none"
            }
        """
    }
}
