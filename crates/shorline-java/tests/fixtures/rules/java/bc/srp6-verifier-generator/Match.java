package org.harborline.signin;

import org.bouncycastle.crypto.agreement.srp.SRP6VerifierGenerator;

/** Registers a crew member's password. */
final class CrewRegistration {
    SRP6VerifierGenerator generator() {
        return new SRP6VerifierGenerator();
    }
}
