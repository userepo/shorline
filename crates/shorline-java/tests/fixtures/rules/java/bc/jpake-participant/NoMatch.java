package org.harborline.pairing;

import org.bouncycastle.crypto.agreement.jpake.JPAKEParticipant;
import org.bouncycastle.crypto.agreement.jpake.JPAKERound1Payload;

/** Uses a participant made elsewhere. */
final class TugPairingReply {
    JPAKERound1Payload first(JPAKEParticipant participant) {
        return participant.createRound1PayloadToSend();
    }
}
