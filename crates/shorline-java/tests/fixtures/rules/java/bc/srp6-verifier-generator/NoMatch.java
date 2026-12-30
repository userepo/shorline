package org.harborline.signin;

import java.math.BigInteger;
import org.bouncycastle.crypto.agreement.srp.SRP6VerifierGenerator;

/** Uses a generator made elsewhere. */
final class CrewVerifiers {
    BigInteger verifier(SRP6VerifierGenerator generator, byte[] salt, byte[] name, byte[] password) {
        return generator.generateVerifier(salt, name, password);
    }
}
