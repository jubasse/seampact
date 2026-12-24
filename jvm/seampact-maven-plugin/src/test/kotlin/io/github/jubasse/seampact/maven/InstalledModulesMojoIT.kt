package io.github.jubasse.seampact.maven

import io.github.jubasse.seampact.runner.InstalledModule
import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

// What the binary cannot read itself: the version of each module the compile classpath resolves, handed to it as
// `--installed`, a module left out being one the app does not install.
class InstalledModulesMojoIT {
    @TempDir
    lateinit var directory: Path

    private val springBootVersion = System.getProperty("seampact.springBootVersion")

    @Test
    fun handsTheVersionsTheCompileClasspathResolves() {
        val app = MavenApp(directory)
        ReferenceApp.publishSpringRuntime(directory.resolve(OTHER_RUNTIME_REPOSITORY), OTHER_RUNTIME_VERSION)
        app.write("seampact.config.yaml", MavenApp.CONFIG)
        app.writePom(
            app.stubBinaryElement(),
            repositories = "<repository><id>other-runtime</id><url>${directory.resolve(OTHER_RUNTIME_REPOSITORY).toUri()}</url></repository>",
            dependencies = app.springDependencies(OTHER_RUNTIME_VERSION),
        )

        val run = app.run("generate-sources")

        assertTrue(run.succeeded, run.output)
        val installed = INSTALLED_OPTION.findAll(app.stub.launchedRuns().single()).associate { it.groupValues[1] to it.groupValues[2] }
        val expected = mapOf(
            InstalledModule.SPRING_BOOT.coordinates to springBootVersion,
            InstalledModule.SPRING_RUNTIME.coordinates to OTHER_RUNTIME_VERSION,
        )
        assertEquals(expected, installed)
    }

    @Test
    fun refusesAClasspathWithNoneOfTheModules() {
        val app = MavenApp(directory)
        app.write("seampact.config.yaml", MavenApp.CONFIG)
        app.writePom(app.stubBinaryElement(), dependencies = "")

        val refused = app.run("generate-sources")

        assertFalse(refused.succeeded, "the build fails")
        assertTrue("framework.version.unresolved: entry 'server'" in refused.output, refused.output)
        assertEquals(emptyList(), app.stub.launchedRuns(), "the binary would only warn, so it does not run")
    }

    private companion object {
        const val OTHER_RUNTIME_REPOSITORY = "other-runtime-repository"
        const val OTHER_RUNTIME_VERSION = "999.1.0"
        val INSTALLED_OPTION = Regex("--installed ([^= ]+)=([^ ]+)")
    }
}
