package org.harborline.signin;

import org.bouncycastle.crypto.agreement.srp.SRP6Server;

/** The harbor's side of a sign-in. */
final class HarborSignIn {
    SRP6Server start() {
        return new SRP6Server();
    }
}
