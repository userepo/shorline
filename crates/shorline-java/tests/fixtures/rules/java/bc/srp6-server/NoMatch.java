package org.harborline.signin;

import java.math.BigInteger;
import org.bouncycastle.crypto.agreement.srp.SRP6Server;

/** Uses a server made elsewhere. */
final class HarborSignInReply {
    BigInteger credentials(SRP6Server server) {
        return server.generateServerCredentials();
    }
}
