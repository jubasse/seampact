package io.github.jubasse.seampact.runner

/** The build could not resolve an artefact; [message] is the build tool's own reason. */
public class ArtefactUnresolvedException(message: String, cause: Throwable? = null) : Exception(message, cause)
