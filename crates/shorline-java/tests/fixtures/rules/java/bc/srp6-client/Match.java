package org.harborline.signin;

import org.bouncycastle.crypto.agreement.srp.SRP6Client;

/** The crew app's side of a sign-in. */
final class CrewSignIn {
    SRP6Client start() {
        SRP6Client client = new SRP6Client();
        return client;
    }
}
