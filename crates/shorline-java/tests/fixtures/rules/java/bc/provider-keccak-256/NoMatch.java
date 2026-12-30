package org.harborline.ledger;

/** This project's own Keccak, which is not BouncyCastle's. */
final class LedgerMarks {
    Object mark() {
        return new Keccak.Digest256();
    }

    static final class Keccak {
        static final class Digest256 {}
    }
}
