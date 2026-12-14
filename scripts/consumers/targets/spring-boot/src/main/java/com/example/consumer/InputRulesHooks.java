package com.example.consumer;

import com.example.inputrules.api.InputRulesDecider;
import com.example.inputrules.api.InputRulesScopeResolver;
import com.example.inputrules.api.InputRulesUnexpectedErrorListener;
import com.example.inputrules.api.UserAuthenticateHook;
import com.example.inputrules.api.UserAuthenticateRequest;
import com.example.inputrules.api.schemas.UserPrincipal;
import io.github.jubasse.seampact.hooks.AuthenticateResult;
import io.github.jubasse.seampact.hooks.Decision;
import io.github.jubasse.seampact.hooks.ResolvedScope;
import io.github.jubasse.seampact.hooks.ScopeIdSource;
import io.github.jubasse.seampact.hooks.ScopeResolution;
import io.github.jubasse.seampact.springboot.runtime.Denial;
import io.github.jubasse.seampact.springboot.runtime.RequirementCall;
import io.github.jubasse.seampact.springboot.runtime.ScopeCall;
import java.util.Optional;
import java.util.Set;
import org.springframework.stereotype.Component;

/** The `inputRules` api's hook doubles, which answer as the `tasks` api's do. */
final class InputRulesHooks {
    private static final String API = "inputRules";

    private InputRulesHooks() {}

    /** The `user` identity: the bearer token of the credentials, as the `tasks` api's double reads it. */
    @Component
    static final class UserHook implements UserAuthenticateHook {
        @Override
        public AuthenticateResult<UserPrincipal, Denial> authenticate(UserAuthenticateRequest request) {
            SuiteControl.recordHookCall("authenticate:user", API, request.operation().id());
            SuiteControl.throwScriptedHookFailure("authenticate:user");

            return UserTokens.userIdOf(request.credentials().bearer(), Optional.empty())
                    .<AuthenticateResult<UserPrincipal, Denial>>map(userId -> new AuthenticateResult.Authenticated<>(new UserPrincipal(userId)))
                    .orElseGet(() -> new AuthenticateResult.Denied<>(Denial.of("api.unauthenticated")));
        }
    }

    /** Denies what the script denies; allows every other right. */
    @Component
    static final class ScriptedDecider implements InputRulesDecider {
        @Override
        public Set<String> names() {
            return Set.of(EVERY_NAME);
        }

        @Override
        public Decision<Denial> decide(RequirementCall request) {
            SuiteControl.recordHookCall("decide:" + request.name(), API, request.operation().id(), request.bucket());
            SuiteControl.throwScriptedHookFailure("decide:" + request.name());

            return SuiteControl.scriptedDecision(request.name(), Purposes.nameOf(request.purpose()))
                    .<Decision<Denial>>map(code -> new Decision.Denied<>(Denial.of(code)))
                    .orElseGet(Decision.Allowed::new);
        }
    }

    /** Resolves a declared channel id to itself. */
    @Component
    static final class ChannelResolver implements InputRulesScopeResolver {
        @Override
        public String scope() {
            return "channel";
        }

        @Override
        public ScopeResolution<ResolvedScope<?, ?>, Denial> resolveScope(ScopeCall request) {
            if (!(request.source() instanceof ScopeIdSource.Declared<Object> declared)) {
                throw new IllegalStateException("the consumer resolves declared scope ids only, not '" + request.scope() + "'");
            }

            return new ScopeResolution.Resolved<>(new ResolvedScope<>(request.scope(), declared.id(), Optional.empty()));
        }
    }

    /** Writes each unexpected failure to the log, which the log-lines route captures. */
    @Component
    static final class InputRulesUnexpectedErrors implements InputRulesUnexpectedErrorListener {
        @Override
        public void onUnexpectedError(UnexpectedFailure failure) {
            UnexpectedFailures.log(failure.api(), failure.operation(), failure.reason(), failure.cause());
        }
    }
}
