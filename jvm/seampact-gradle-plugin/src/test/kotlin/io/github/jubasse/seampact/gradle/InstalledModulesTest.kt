package io.github.jubasse.seampact.gradle

import io.github.jubasse.seampact.runner.InstalledModule
import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import io.github.jubasse.seampact.runner.runnerVersion
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path
import kotlin.test.assertEquals
import kotlin.test.assertTrue

// What the binary cannot read itself: the version of each module the main compile classpath resolves, handed to
// `generate` and `check` as `--installed`, a module left out being one the app does not install.
class InstalledModulesTest {
    @TempDir
    lateinit var directory: Path

    private val springBootVersion = System.getProperty("seampact.springBootVersion")

    @Test
    fun handsGenerateAndCheckTheVersionsOfTheCompileClasspath() {
        val app = SampleApp(directory)
        app.writeFileConfigApp()

        app.run("seampactGenerate", "seampactCheck")

        val expected = mapOf(
            InstalledModule.SPRING_BOOT.coordinates to springBootVersion,
            InstalledModule.SPRING_RUNTIME.coordinates to runnerVersion(),
        )
        assertEquals(mapOf(GENERATE to expected, CHECK to expected), installedByCommand(app))
    }

    @Test
    fun handsSpringSecurityWhenTheClasspathResolvesIt() {
        val app = SampleApp(directory)
        app.writeFileConfigApp("implementation(\"org.springframework.boot:spring-boot-starter-security\")")

        app.run("seampactGenerate")

        val installed = installedByCommand(app).getValue(GENERATE)
        assertEquals(InstalledModule.entries.map { it.coordinates }.toSet(), installed.keys)
    }

    @Test
    fun handsTheVersionAForcedVersionResolves() {
        val app = SampleApp(directory)
        ReferenceApp.publishSpringRuntime(directory.resolve(OTHER_RUNTIME_REPOSITORY), OTHER_RUNTIME_VERSION)
        app.write("seampact.config.yaml", SampleApp.CONFIG)
        app.writeBuildScript(
            "seampact {\n${app.stubBinaryBlock()}\n}",
            "implementation(\"${InstalledModule.SPRING_RUNTIME.coordinates}\") { version { strictly(\"$OTHER_RUNTIME_VERSION\") } }",
            "maven { url = uri(\"$OTHER_RUNTIME_REPOSITORY\") }",
        )

        app.run("seampactGenerate")

        assertEquals(OTHER_RUNTIME_VERSION, installedByCommand(app).getValue(GENERATE)[InstalledModule.SPRING_RUNTIME.coordinates])
    }

    @Test
    fun leavesOutAModuleTheClasspathDoesNotResolve() {
        val app = SampleApp(directory)
        app.write("seampact.config.yaml", SampleApp.CONFIG)
        app.writeBuildScript(
            "seampact {\n${app.stubBinaryBlock()}\n}\n" +
                "configurations.implementation { exclude(group = \"io.github.jubasse.seampact\", module = \"seampact-spring-runtime\") }",
        )

        app.run("seampactGenerate")

        assertEquals(setOf(InstalledModule.SPRING_BOOT.coordinates), installedByCommand(app).getValue(GENERATE).keys)
    }

    @Test
    fun refusesAClasspathWithNoneOfTheModules() {
        val app = SampleApp(directory)
        app.write("seampact.config.yaml", SampleApp.CONFIG)
        app.writeBuildScript(
            "seampact {\n${app.stubBinaryBlock()}\n}\n" +
                "configurations.configureEach {\n" +
                "    exclude(group = \"org.springframework.boot\")\n" +
                "    exclude(group = \"io.github.jubasse.seampact\", module = \"seampact-spring-runtime\")\n" +
                "}",
        )

        val refused = app.fail("seampactGenerate")

        assertTrue("framework.version.unresolved: entry 'server'" in refused.output, refused.output)
        assertEquals(emptyList(), app.stub.launchedRuns(), "the binary would only warn, so it does not run")
    }

    // The `--installed` values of each launched run, by command.
    private fun installedByCommand(app: SampleApp): Map<String, Map<String, String>> =
        app.stub.launchedRuns().associate { run ->
            val installed = INSTALLED_OPTION.findAll(run).associate { it.groupValues[1] to it.groupValues[2] }

            run.substringBefore(' ') to installed
        }

    private companion object {
        const val GENERATE = "generate"
        const val CHECK = "check"
        const val OTHER_RUNTIME_REPOSITORY = "other-runtime-repository"
        const val OTHER_RUNTIME_VERSION = "999.1.0"
        val INSTALLED_OPTION = Regex("--installed ([^= ]+)=([^ ]+)")
    }
}
