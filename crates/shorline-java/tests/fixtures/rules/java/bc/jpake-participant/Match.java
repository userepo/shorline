package org.harborline.pairing;

import org.bouncycastle.crypto.agreement.jpake.JPAKEPrimeOrderGroups;
import org.bouncycastle.crypto.agreement.jpake.JPAKEParticipant;

/** Pairs a tug with the harbor by a short code. */
final class TugPairing {
    JPAKEParticipant usual(String id, char[] code) {
        return new JPAKEParticipant(id, code);
    }

    JPAKEParticipant chosen(String id, char[] code) {
        return new JPAKEParticipant(id, code, JPAKEPrimeOrderGroups.NIST_3072);
    }
}
