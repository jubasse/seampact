package io.github.jubasse.seampact.gradle

import org.gradle.api.GradleException

/** A run the plugin or the binary refused, with the reason the build ends on. */
internal class SeampactRefusedException(reason: String) : GradleException(reason)
