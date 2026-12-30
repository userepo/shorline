package org.harborline.signin;

import java.math.BigInteger;
import org.bouncycastle.crypto.agreement.srp.SRP6Client;

/** Uses a client made elsewhere. */
final class CrewSignInReply {
    BigInteger credentials(SRP6Client client, byte[] salt, byte[] name, byte[] password) {
        return client.generateClientCredentials(salt, name, password);
    }
}
