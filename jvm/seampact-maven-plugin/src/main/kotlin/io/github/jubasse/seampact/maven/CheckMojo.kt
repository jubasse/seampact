package io.github.jubasse.seampact.maven

import io.github.jubasse.seampact.runner.LaunchCommand
import org.apache.maven.plugins.annotations.LifecyclePhase
import org.apache.maven.plugins.annotations.Mojo
import org.apache.maven.plugins.annotations.ResolutionScope
import org.eclipse.aether.RepositorySystem
import javax.inject.Inject

/**
 * The `check` goal, bound to `verify`: the pinned binary checks each bundle source, the files `generate` writes and the
 * OpenAPI documents against the ones on disk (ADR 0011 `checks`, ADR 0015). Nothing is written.
 */
@Mojo(name = "check", defaultPhase = LifecyclePhase.VERIFY, threadSafe = true, requiresDependencyResolution = ResolutionScope.COMPILE)
public class CheckMojo @Inject constructor(repositorySystem: RepositorySystem) : SeampactMojo(repositorySystem) {
    override fun execute() {
        val settings = launchSettings()

        runBinary(settings, LaunchCommand.CHECK, appLayout(settings), installedModules(), buildDirectory)
    }
}
