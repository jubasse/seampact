//! The installed JVM modules a build tool hands over (`--installed <group:artifact>=<version>`):
//! only the build resolves the compile classpath, so the binary cannot read these versions itself.

use indexmap::IndexMap;
use seampact_js::is_ecmascript_white_space;
use thiserror::Error;

/// A module whose version, or presence, a run reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JvmModule {
    /// Spring Boot, checked against the compatibility matrix.
    SpringBoot,
    /// The runtime the generated Spring code imports.
    SpringRuntime,
    /// The Spring Security module the generated beans compile against.
    SpringSecurityWeb,
    /// The Spring Security module the generated matchers customizer compiles against.
    SpringSecurityConfig,
}

impl JvmModule {
    /// Every module, in the order the messages list them.
    pub const ALL: [Self; 4] = [
        Self::SpringBoot,
        Self::SpringRuntime,
        Self::SpringSecurityWeb,
        Self::SpringSecurityConfig,
    ];

    /// The module's `<group>:<artifact>`.
    #[must_use]
    pub const fn coordinates(self) -> &'static str {
        match self {
            Self::SpringBoot => "org.springframework.boot:spring-boot",
            Self::SpringRuntime => "io.github.jubasse:seampact-spring-runtime",
            Self::SpringSecurityWeb => "org.springframework.security:spring-security-web",
            Self::SpringSecurityConfig => "org.springframework.security:spring-security-config",
        }
    }

    fn from_coordinates(coordinates: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|module| module.coordinates() == coordinates)
    }
}

/// The coordinates of every module, as a message lists them.
pub(crate) fn listed_coordinates() -> String {
    JvmModule::ALL.map(JvmModule::coordinates).join(", ")
}

/// Why the values of `--installed` are refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseInstalledModulesError {
    /// A value is not `<group:artifact>=<version>`.
    #[error("`--installed` takes <group:artifact>=<version>, not '{value}'.")]
    Malformed {
        /// The value as written.
        value: String,
    },
    /// A value names a module no check reads.
    #[error(
        "`--installed` reads no version of '{coordinates}'; pass only {}.",
        listed_coordinates()
    )]
    Unknown {
        /// The coordinates as written.
        coordinates: String,
    },
    /// Two values name one module.
    #[error(
        "`--installed` names '{coordinates}' twice; pass one version, the one the compile classpath resolves."
    )]
    Repeated {
        /// The module's coordinates.
        coordinates: &'static str,
    },
}

/// The modules on the compile classpath of the generated code; a module it does not hold is
/// absent there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledModules {
    versions: IndexMap<JvmModule, String>,
}

impl InstalledModules {
    /// Reads the values of `--installed`; `None` without one, since nothing is then known of the
    /// classpath.
    ///
    /// # Errors
    ///
    /// [`ParseInstalledModulesError`] for the first value that is malformed, unknown or repeated.
    pub fn parse(values: &[String]) -> Result<Option<Self>, ParseInstalledModulesError> {
        let mut versions = IndexMap::with_capacity(values.len());

        for value in values {
            let (coordinates, version) = value
                .split_once('=')
                .filter(|(coordinates, version)| {
                    !coordinates.is_empty()
                        && !version.is_empty()
                        && !version.contains(is_ecmascript_white_space)
                })
                .ok_or_else(|| ParseInstalledModulesError::Malformed {
                    value: value.clone(),
                })?;
            let module = JvmModule::from_coordinates(coordinates).ok_or_else(|| {
                ParseInstalledModulesError::Unknown {
                    coordinates: coordinates.to_owned(),
                }
            })?;

            if versions.insert(module, version.to_owned()).is_some() {
                return Err(ParseInstalledModulesError::Repeated {
                    coordinates: module.coordinates(),
                });
            }
        }

        Ok((!versions.is_empty()).then_some(Self { versions }))
    }

    /// The version of `module`; `None` when the classpath does not hold it.
    #[must_use]
    pub fn version_of(&self, module: JvmModule) -> Option<&str> {
        self.versions.get(&module).map(String::as_str)
    }
}
