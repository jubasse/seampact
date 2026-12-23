package io.github.jubasse.seampact.runner

import io.github.jubasse.seampact.runner.binary.BinaryInstaller
import io.github.jubasse.seampact.runner.binary.BinaryOutput
import io.github.jubasse.seampact.runner.bundle.BundleArtefactResolver
import io.github.jubasse.seampact.runner.bundle.ResolvedBundle
import io.github.jubasse.seampact.runner.fixtures.ReferenceApp
import org.junit.jupiter.api.condition.DisabledOnOs
import org.junit.jupiter.api.condition.OS
import org.junit.jupiter.api.io.TempDir
import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.listDirectoryEntries
import kotlin.io.path.writeText
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertTrue

// What a plugin does around the binary: the refusals only the build can tell, and the bundles it unpacks for one run.
@DisabledOnOs(OS.WINDOWS)
class AppRunTest {
    @TempDir
    lateinit var directory: Path

    private val printed = mutableListOf<String>()
    private val recorded = object : BinaryOutput {
        override fun standardOutput(line: String) {
            printed += line
        }

        override fun standardError(line: String) {
            printed += line
        }
    }

    private val springLayout = AppLayout.EMPTY.copy(entries = listOf(EntryLayout("server", "spring-boot", "/out/server")))
    private val bundleLayout = AppLayout.EMPTY.copy(mavenSources = mapOf("contract" to ReferenceApp.VALID_BUNDLE_COORDINATES))
    private val noArtefact = BundleArtefactResolver { throw IOException("offline") }

    @Test
    fun refusesASpringEntryOnAClasspathWithoutAnyModuleAndStartsNoBinary() {
        val refused = assertIs<LaunchOutcome.Refused>(run(springLayout, noArtefact))

        assertEquals("framework.version.unresolved", refused.code)
        assertTrue("entry 'server'" in refused.message && "Add Spring Boot 4 " in refused.fix, refused.text)
        assertEquals(emptyList(), printed)
    }

    @Test
    fun handsTheUnpackedBundleOverAndRemovesIt() {
        val outcome = run(bundleLayout, { ResolvedBundle(publishedBundle(), fromLocalRepository = true) })

        assertEquals(LaunchOutcome.Exited(0), outcome)
        assertTrue("seampact-bundle.json" in printed, "$printed")
        assertEquals(emptyList(), directory.resolve("tmp").listDirectoryEntries(), "the unpacked bundle is removed after the run")
    }

    @Test
    fun refusesALocalBundleWhereTheConfigOrTheEnvironmentRefusesLocalSources() {
        val local = BundleArtefactResolver { ResolvedBundle(publishedBundle(), fromLocalRepository = true) }

        val byConfig = assertIs<LaunchOutcome.Refused>(run(bundleLayout.copy(allowLocal = false), local))
        val byEnvironment = assertIs<LaunchOutcome.Refused>(run(bundleLayout, local, mapOf(ALLOW_LOCAL_VARIABLE to "false")))

        assertTrue(byConfig.code == "bundle.source-local" && "(allowLocal: false)" in byConfig.message, byConfig.text)
        assertTrue(byEnvironment.code == "bundle.source-local" && "(SEAMPACT_ALLOW_LOCAL=false)" in byEnvironment.message, byEnvironment.text)
        assertEquals(emptyList(), printed)
    }

    @Test
    fun namesTheSourceOfABundleItCannotResolveOrRead() {
        val notATarball = directory.resolve("contract.tgz").also { it.writeText("not gzip") }

        val unresolved = assertIs<LaunchOutcome.Refused>(run(bundleLayout, noArtefact))
        val unreadable = assertIs<LaunchOutcome.Refused>(run(bundleLayout, { ResolvedBundle(notATarball, fromLocalRepository = false) }))

        assertTrue(unresolved.code == "bundle.artefact-unreadable" && "source 'contract'" in unresolved.message, unresolved.text)
        assertEquals("bundle.archive-invalid", unreadable.code)
    }

    private fun publishedBundle(): Path {
        ReferenceApp.publishValidBundle(directory.resolve("repository"))

        return directory.resolve("repository/com/example/contract/1.0.0/contract-1.0.0.tgz")
    }

    // The stub lists the bundle directory it is handed, the last option's value.
    private fun run(layout: AppLayout, artefacts: BundleArtefactResolver, environment: Map<String, String> = emptyMap()): LaunchOutcome {
        val stub = directory.resolve("stub").also { it.writeText("#!/bin/sh\nfor last; do :; done\nls \"\${last#*=}\"\n") }
        val settings = LaunchSettings(
            buildTool = BuildTool("the test plugin", "test generate", "add the repository", "the test cache", "install {version}"),
            appDirectory = Files.createDirectories(directory.resolve("app")),
            dslTree = null,
            dslName = "the test DSL",
            binary = BinarySettings(null, emptyMap(), "$stub", BinaryInstaller.sha256Of(stub)),
            binaryCacheDirectory = directory.resolve("cache"),
            temporaryDirectory = directory.resolve("tmp"),
            environment = System.getenv() - ALLOW_LOCAL_VARIABLE + environment,
            resolveBinaryArtefact = { error("no artefact to resolve") },
        )

        return runApp(settings, LaunchCommand.GENERATE, layout, emptyMap(), artefacts, recorded)
    }
}
