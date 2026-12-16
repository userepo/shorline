# Accuracy

How often Shorline is right, measured by reading the code of public Java projects. The reading was automated: see [The second labeler](#the-second-labeler). This folder holds the method, the projects, the scripts and, once the run is done, the labels and the results. Everything here was fixed before any new project was scanned: the rules for labels, the projects and their commits, and the seed of every random draw. The few changes made since are listed under [Changes after the first scan](#changes-after-the-first-scan).

## What is measured

| Number | Question |
| --- | --- |
| Precision of calls that alert, outside test code | Is a call Shorline flags really that call, with that algorithm and verdict? This is the headline. |
| Precision of calls that alert, in test code | The same, in code that does not ship |
| Precision of calls rated `fine` | Is a call Shorline lets pass really that call? A wrong one is a missed alert |
| Recall, found | Of the crypto calls in the code, how many does Shorline report at all? |
| Recall, named | How many does it report with the right algorithm? |
| Why calls are missed | What a fix would gain |

- **Calls that alert** are the calls with the verdict `weak-now` or `quantum-vulnerable`: the results in the SARIF file, and what `--fail-on quantum-vulnerable` counts.
- **The aim** is at least 90% precision for calls that alert outside test code, pooled over the new projects. Recall has no aim; it is reported as measured.
- **Not measured:** calls whose algorithm Shorline cannot read (`unknown`), name constants, keys built from bytes, TLS contexts that ask for no retired version, and libraries found in build files. They get no precision number.

## The projects

[projects.tsv](projects.tsv) lists each project with its commit and its test directories. Each project has a role:

| Role | Meaning |
| --- | --- |
| `known` | Used while Shorline was written. Its numbers flatter Shorline, so they are reported apart and never as the headline |
| `first` | New. Scanned first; its results may lead to fixes |
| `held-back` | New. Not scanned until any fixes are released, so the numbers after a fix come from code no fix was made for |
| `reserve` | New. Kept back longest: scanned once the fixes are done, as a check on code that none of them was made for |

The headline is all new projects when the first results lead to no fixes. When they do, the headline is the held-back projects on the release with the fixes, with the earlier numbers beside it, and the first projects scanned again are marked as seen during the fixes. The reserve has a row of its own beside the headline.

**A project scanned again with a later build** keeps its commit and the files drawn for recall:

- **The draw is made again** over the new scan. A call's key leaves out the build, so a call keeps its place in the order. A new call can push an earlier one out of a group that has a limit.
- **A first label is copied from the last build labeled only when nothing about the call changed:** its group, path, line, rule, symbol and algorithm, the SARIF results on its line, its mark as a default, and its occurrence in the CBOM, apart from rules that other calls add to a component it shares. Every other call is labeled anew.
- **The second labeler's tenth is drawn again** for the new build, so it can take calls whose first label was copied.
- **Each call listed for recall gets a row for the new build,** with `found`, `named` and `covered` set from the new scan and the new build's README.
- **The known projects are scanned again too.** Their row stays apart and is never the headline.

Each commit is the head of the project's default branch when the list was made, early on 11 Dec 2026 (UTC), or, for the known projects, the commit already in use.

## Test code

Code for tests, examples, samples and benchmarks is test code. A path is test code when it lies below one of these directories:

- In every project: `**/src/test*/`, `**/src/it/`, `**/src/integration-test/`, `**/src/integrationTest/` and `**/src/jmh/`.
- The directories listed for the project in `projects.tsv`, chosen from each project's file list before any scan.

A pattern matches one directory per part, from the repository's root: `*` matches within a part, and `**` any number of parts.

## Precision

**What is checked.** One call is one place in one file, with the algorithm Shorline gives it. For each project and each build of Shorline, `score.py draw` takes:

| Group | Calls | At most |
| --- | --- | --- |
| `alert` | Calls that alert, outside test code | 50 |
| `alert-test` | Calls that alert, in test code | 15 |
| `fine` | Calls rated `fine`, outside test code | 15 |
| `weak-now` | Every `weak-now` call outside test code that `alert` did not take | All |

- A wrong `weak-now` call is a wrong high-severity alert, so every one is checked. Those that `alert` did not take get a table of their own and stay out of the numbers for `alert`.
- Calls that alert come from the SARIF file. Calls rated `fine` come from the CBOM, from components whose confidence is `high` or `default`: a default names the algorithm the code passes unless it is given another. The CBOM also lists keys built from bytes, as components whose asset type is `related-crypto-material`; `score.py` leaves those out, since a key spec is counted apart, in `recall.tsv`. And it lists name constants; `score.py` tells a call from a constant by its snippet: in a call, the symbol's last name is followed by `(`, such as `getInstance` for `Cipher.getInstance`, or `SHA256Digest` for `new SHA256Digest`, written with or without its package. It stops when an occurrence has no symbol or snippet, or when the snippet contradicts its component, such as a call in a component that holds only constants.
- **The draw is by hash,** so anyone can repeat it in any language. Items are sorted by the SHA-256, in hex, of the seed, a purpose and the item's key, joined by `|`, and the first are taken. The seed is in `score.py`.
  - A call's key is its project, path, line, SARIF rule (`fine` for a call rated `fine`) and algorithm, joined by `|`, with `|2`, `|3` and so on added to repeats in the order of the SARIF file, or of the CBOM for calls rated `fine`. Its purpose is `precision`. Its id is the first 12 hex digits of the SHA-256 of its build and key, joined by `|`.
  - A file's key is its path, and its purpose is `files|PROJECT|GROUP`.
  - The second labeler's tenth is drawn over the calls' ids with the purpose `check`, and over the files' paths with `check|PROJECT`. It takes a tenth, rounded up, of all the calls drawn for one project and build, whatever their group, and a tenth, rounded up, of the files drawn for the project.

**Labels.** Each call drawn gets one:

| Label | When |
| --- | --- |
| `correct` | All three hold: the line calls or builds the API the finding names, with the real class (`java.security`, `javax.crypto`, `javax.net.ssl` or `org.bouncycastle`, by its full name or by an import of the class, its package or its module); the algorithm or protocol is one the code can select there, read with the rules on several names below; and the verdict is the one Shorline's policy gives it as the code uses it, read with the rules on verdicts below |
| `wrong` | Anything else, with a reason: `class` (a class of the same name from another package), `algorithm`, `verdict`, `repeat` (an exact repeat of another finding) or `other` |
| `uncertain` | The labeler cannot settle it. The second labeler settles it, giving a reason if it is wrong; if neither can, it counts as wrong, with the reason `unsettled` |

- **One call may give several findings,** such as the agreement, KDF and cipher of one integrated-encryption engine. Each is judged alone; only an exact repeat is a double count.
- **Details** (key size, curve, mode, padding, digest) are scored apart: `right`, `wrong` (any detail wrong) or `none` (none reported).
- **A protocol is judged by the version the code asks for,** not by what a JDK then runs: current JDKs turn retired versions off for a client, and do not limit a server by the name.
- **The policy is not on trial.** Precision covers finding the call and applying the policy as written. The labels give the algorithm of every call checked, for anyone who disputes the policy itself.

**Rules on several names.** One call can select one of several algorithms, and Shorline then gives a finding for each. It marks a finding as a default when code outside the file can set another name:

| Case | Label |
| --- | --- |
| The code can pass several names: a local set in several branches, the two sides of `?:`, or a method that returns one of several names | Each finding is judged alone. It is `correct` when some path through the file passes that name to that call. Which path runs in practice is not the question |
| No path passes the name to the call, such as one that is always replaced first, or one set just before a `return` or a `throw` | `wrong`, with the reason `algorithm` |
| A default: the name the code passes unless a caller, a setter or another file sets another | `correct` by the same test: some path through the file passes that name. The note has the word `default`, and says so when every caller in the project is seen to set another name |
| The mark itself is off: a default that nothing outside the file can change, or a finding with no mark where something can | The mark does not change the label. The note has the words `wrong mark` |
| A name the code can pass and Shorline does not report | Nothing here: a missed name is a matter for recall |

- **The results count the defaults,** and also give precision without them. They rest on a weaker claim than the rest: the algorithm is the one used unless someone picks another.
- **The results also count the places.** A call with three names adds three findings to precision but one place in the code, so the number of places goes beside the number of findings.

**Three rules on verdicts.** The first two are needed since the same hash can be weak in one place and not in another. The third is for keys the policy rates by size:

| Case | Label |
| --- | --- |
| A broken hash that the code passes, as an object or a name, to a construction the policy rates as not weak when named, such as HMAC, a key-derivation function or PBKDF2 | `wrong`: Shorline contradicts its own policy, since `PBKDF2WithHmacSHA1` by name is not weak |
| A broken hash used as a plain digest, for any purpose, such as SHA-1 for a cache key; a hash the code feeds into a loop of its own counts as this, and so does one the code runs itself on a value it then gives to such a construction, such as a long password hashed before it becomes an HMAC key | `correct`, with a note. It is still SHA-1 in the inventory, and the notes show how many alerts a team would likely dismiss |
| A key the policy rates by its size, such as RSA, DSA or DH, whose size Shorline does not report | `correct` as `quantum-vulnerable`, with a note that gives the size where the code shows one. The policy rates a key `weak-now` only where Shorline can read its size, so this is the policy's verdict even when the key in use is under 2048 bits. The results also give precision with some of these calls counted as wrong: those where the Java source shows that the key is under 2048 bits, by a size it passes or a key written out in it. A key whose size the source does not show, one read from a file, or one that the other side of an exchange picks, is not one of them |

## Recall

Ground truth cannot come from Shorline, so it comes from reading files.

**What counts as a call that selects an algorithm:**

| Counts | Examples |
| --- | --- |
| `getInstance` on a JDK class that runs or prepares a crypto operation | `AlgorithmParameterGenerator`, `AlgorithmParameters`, `Cipher`, `KDF`, `KEM`, `KeyAgreement`, `KeyFactory`, `KeyGenerator`, `KeyPairGenerator`, `Mac`, `MessageDigest`, `SecretKeyFactory`, `Signature` |
| A JDK spec built with a curve or parameter-set name | `new ECGenParameterSpec("secp256r1")`, `new NamedParameterSpec("X25519")` |
| A curve looked up in a BouncyCastle table | `ECNamedCurveTable.getParameterSpec`, `CustomNamedCurves.getByName` and the other `*NamedCurves` classes |
| Building a class of `org.bouncycastle.crypto` or `org.bouncycastle.pqc.crypto` that runs an algorithm | Engines, digests, signers, agreements, key-derivation functions, MACs, key-pair generators |
| A BouncyCastle call that takes an algorithm's name as a string | `new JcaContentSignerBuilder("SHA256withRSA")` |
| Other BouncyCastle code that runs a named algorithm | Provider classes such as `new Keccak.Digest256()`, and static key derivation such as `SCrypt.generate(...)` |

Three rules on what one call is:

- **A class built inline as the argument of another counted class is part of that call.** `new HMac(new SHA512Digest())` is one call, HMAC with SHA-512, and `new PKCS5S2ParametersGenerator(new SHA256Digest())` is one call, PBKDF2 with HMAC-SHA256. It is named only if the whole algorithm is.
- **A spec given to a generator in the same method counts with the generator's call,** even on another line. A spec used any other way counts on its own.
- **A call that can select several algorithms is one call.** Its `algorithm` lists every name the file shows for it, joined by ` or `, with `or parameter` added when code outside the file can set another. `parameter` alone means the file shows none.

Counted apart, by kind, and not in recall:

| Kind | Why |
| --- | --- |
| `key-spec`: `SecretKeySpec` and other key and parameter specs | They label a key or carry parameters; the call that uses them selects the algorithm and is counted. Shorline lists a `SecretKeySpec` as a key in the CBOM, with no alert, and that list is not measured |
| `tls` | It selects a protocol and not an algorithm. A call that asks for a retired version alerts, so its alert is checked for precision like any other |
| `random`, `keystore`, `certificate` | Outside what Shorline looks for today |
| `config`: algorithms named only in configuration, XML or JSON | The same |
| `other`: any other use of cryptography the labeler notes | Recorded so nothing seen is lost; the note says what it is |

**The method:**

1. **Candidates,** outside test code and outside hidden directories, which Shorline skips by design, found by plain text search that shares no code with Shorline:
   - `likely`: files whose text matches one of the kinds of call above.
   - `other`: the rest of the files that mention `java.security.`, `javax.crypto.` or `org.bouncycastle.`, or call any `getInstance(`.
2. **Sample:** 25 `likely` and 10 `other` files for each project, drawn by hash, or all of a group that has fewer.
3. **Label first.** The labeler reads each file and lists every call that counts, whether Shorline has a rule for it or not. Only then does the labeler open Shorline's output for that file. A call's line is the line where its expression starts, as Shorline reports it: for `MessageDigest` on one line and `.getInstance("SHA-1")` on the next, the line of `MessageDigest`, though javac's errors and stack traces give the line of `.getInstance`.
4. **Found:** Shorline reports something at that line. A key built from bytes is no call, so one reported at that line does not count. **Named:** it reports the right algorithm there. A wrong algorithm counts as found, not named. `score.py score --scans` checks every `found` against the scan of its build. Where a call can select several algorithms:
   - It is named only when Shorline reports every name the file shows for it, and no wrong one. In a `switch` with cases for EC and DSA and RSA as the fallback, RSA alone is not enough. The note then has the word `partial`, and the cause is why the others were not read.
   - Names that only code outside the file can set do not count against it. So a call whose file shows one name, its default, is named when that default is reported. The note has the word `default`, and the results say how many calls are named only by a default.
5. **Covered:** each call is also marked as going through an API that the README of the build measured says Shorline reads, or not. Recall is given over all calls and over covered calls.
6. **Weights.** The groups are sampled at different rates, and calls in `other` files are mostly ones Shorline has no rule for, so mixing them unweighted would flatter recall. Each file stands for the files of its group that were not read: its weight is the group's size over the number read.
7. **Pooled recall** is the weighted calls found over the weighted calls, summed over the projects. A project with more calls counts for more. Its 95% interval comes from drawing the files again with replacement, inside each project and group, 2,000 times by hash.
8. **Each call not named gets a cause:** `other-file` (a constant in another file or library), `parameter` (a parameter or field), `config`, `no-rule`, `name-missing` (an algorithm or class name Shorline's tables lack), `wrong-name`, `wrapper` (the project's own method), `not-read` (a file Shorline skipped) or `bug`.

## The second labeler

- **Both labelers were automated.** The same tool did both passes, the second in a fresh session, and no person checked the labels. Two passes by one tool can share a mistake, so their agreement shows that the labels are consistent, not that they are right.
- A random tenth of each project's calls and files, drawn by hash, goes to a second labeler, who labels them without seeing the first labels.
- The second labeler also settles every call labeled `uncertain`. A settled call rests on one labeler's judgment, not two, so the results say how many there are.
- The results give the share of labels on which the two agree, over the blind tenth only. If, in any one build, they disagree on more than 5% of the calls labeled `correct`, or of those labeled `wrong`, the first labeler labels every call of that kind in that build again.
- Where a project is scanned again, agreement is given for each build. Pooling the builds can count one call twice, since a copied label can fall in the tenth of both. Calls listed in shared files are compared at the project's first build only.
- The kinds counted apart are a best-effort record, `other` most of all: the agreement on recall is over calls only, and the two labelers' lists of the rest are not compared.

## Reading the results

- Counts are always given. A percentage is given only for 20 calls or more.
- Pooled precision is over the calls drawn, with no weights: a project with 2,000 alerts adds its 50 drawn calls, as one with 50 alerts does. Pooled recall, by contrast, is weighted.
- Pooled precision has a 95% Wilson interval. It treats calls as independent; calls in one project repeat patterns, so the true uncertainty is wider.
- Recall covers the files the text searches match. Crypto reached only through a project's own wrapper classes in other files is outside it.
- Where a project passes algorithm names through fields or parameters, "found" is high and "named" much lower. Both are reported.
- Every result names the Shorline build and each project's commit.
- **The tables end with a receipt:** the SHA-256 of `score.py`, `projects.tsv`, each label file and, with `--scans`, each binary and scan in the folders given. The same files give the same tables, so anyone holding them can tell the tables are theirs. Text files are hashed with CRLF line ends read as LF, as git stores them. A scan run again with the same binary at the same commit gives the same SARIF file. The CBOM's hash leaves out its serial number and timestamp, which change on every scan, and is taken over its JSON with sorted keys and no spaces.

## Changes after the first scan

The first new projects were scanned on 12 Dec 2026. What changed in this method since:

| Date | Change | Why |
| --- | --- | --- |
| 13 Dec 2026 | The line that the kinds counted apart are a best-effort record | The two labelers' lists of uses that are not calls differed in length, and the method did not say how thorough that list should be |
| 14 Dec 2026 | The third rule on verdicts | Seven alerts in Jenkins, a held-back project, use RSA or DH keys whose size Shorline does not report. The first labeler marked them `uncertain`, and the second settled them as `correct` under the policy's wording. The rule was written after that and records that reading; it changed no label at that build |
| 14 Dec 2026 | The rules for a project scanned again, "the build measured" in step 5 of recall, and agreement for each build | The first results led to fixes, so nine projects were scanned again with the next build |
| 15 Dec 2026 | The rules on several names, for precision and for recall | Shorline now reports each name a call can pass, and defaults. The rules were written before any label at that build, but not before its output was seen: each new alert of this kind in the twelve projects scanned by then, four of them in Netty, a held-back project, had been read in the source and judged right before the change was released |
| 15 Dec 2026 | Keys built from bytes are left out, and `tls` is a kind of its own whose retired versions are checked for precision | Shorline now lists both |
| 15 Dec 2026 | CAS moves from `reserve` to `first` | Its first scan showed that Shorline did not read `import module java.base;`, which led to a fix. Before the fix, its alerts were counted, its code was searched for such imports and for `getInstance` calls, and short fragments of 17 files were read, but not the source behind any alert. The same fix came with a new grammar for Java, which changed no result in the other projects |
| 15 Dec 2026 | What a `reserve` is for | It was to be scanned only if the held-back projects fell short. Later fixes changed how every algorithm name is read, so Tomcat was scanned to check them on code they were not made for. Its alerts had been counted, and one of its calls that can pass several names had been read, before the rules on several names were written |
| 15 Dec 2026 | The headline stays with the held-back projects, scanned again | The fixes since their first scan were made for gaps found in other projects. They are no longer unseen, though, so the row says that this is their second scan |
| 15 Dec 2026 | In Tomcat and CAS, 12 of the 38 files were read for recall after Shorline's output for their drawn calls had been seen, and five long files were read by crypto keywords and not line by line | The calls drawn for precision were labeled before the files were read. This departs from step 3 of recall. A text search of all 38 files for the forms of call that count found none missing from the list |
| 15 Dec 2026 | The second labels for 0.1.0-rc.5 were made twice, and the second set is the one kept | The first time, the notes the second labeler started from held the results of the earlier rounds: full agreement, and no alert labeled `wrong` outside test code in the new projects. That could have nudged the labels toward `correct`. The pass was made again in a session that started with no results and no labels, from blank sheets, these rules and the projects' source. Both sets agree with the first labels on every call |
| 15 Dec 2026 | The second rule on verdicts names a hash the code runs itself before a construction | Both second passes asked which rule covers SHA-1 that Elytron's `ScramDigestPasswordImpl` runs on a long password before using it as an HMAC key. Both labelers had read it as a plain digest, and the rule now says so; it changed no label |
| 15 Dec 2026 | The seven Jenkins calls settled by the second labeler are labeled `correct` at 0.1.0-rc.5, not copied as `uncertain` | Nothing about the calls changed, but the third rule on verdicts now covers them. None of them is in the second labeler's tenth for that build, so each still rests on one labeler's judgment, and the results count them that way |
| 15 Dec 2026 | The third rule on verdicts says which calls its second figure counts as wrong | It read as every key whose size Shorline does not report. The figure is there to show the keys that are weak in use. In the held-back projects at 0.1.0-rc.5, this reading gives 31 of 36. Counting every RSA, DSA or DH key with no size as wrong gives 24 of 36, with signatures left out. A key read from a file is left out so that the figure can be checked from the source file alone: two test alerts in CXF decode 1024-bit keys kept in files of the project, and do not count |
| 15 Dec 2026 | The statement that both labelers were automated | This page said "by hand", which reads as the work of people |
| 15 Dec 2026 | The 5% of disagreement that asks for new labels is taken in each build | The rule did not say, and the script took it over all builds together, where one build's disagreement could be lost. The two labelers had not disagreed on any label, so nothing was labeled again |

## Running it

1. Download the Shorline release to measure and check it against the release's `SHA256SUMS`.
2. Clone and scan, into one folder for each build. `run.sh` also writes the binary's version and SHA-256 beside the scans, and refuses a folder that holds another binary's scans. The clones and scans stay outside the repository; the examples keep them in `../accuracy-run`:

   ```sh
   bash accuracy/run.sh path/to/shorline ../accuracy-run/clones ../accuracy-run/scans-0.1.0-rc.2 keycloak web3j
   ```

3. Draw each project's sample into `labels/`:

   ```sh
   python3 accuracy/score.py draw keycloak --scans ../accuracy-run/scans-0.1.0-rc.2 --clones ../accuracy-run/clones
   ```

4. Label `precision.tsv`. Read each file in `files.tsv`, list its calls and other uses in `recall.tsv`, and write its number of calls in `calls`, 0 for none. A file whose `calls` is empty counts as not read.
5. Add the calls labeled `uncertain` to the second labeler's file, who then fills in the three `second-*.tsv` files:

   ```sh
   python3 accuracy/score.py uncertain
   ```

6. Check the labels and print the tables, with `--scans` once for each build's folder:

   ```sh
   python3 accuracy/score.py score --scans ../accuracy-run/scans-0.1.0-rc.2
   ```

The scripts need bash, git and Python 3.10 or later, with no packages. `python3 accuracy/test_score.py` runs the tests of `score.py`.

## Label files

All are tab-separated, with a header line, in `labels/`. An empty field keeps its tab, at the end of a row too, so an editor must not strip trailing whitespace from these files.

| File | One row for | Columns |
| --- | --- | --- |
| `precision.tsv` | Each call drawn | `id`, `project`, `build`, `group`, `path`, `line`, `rule`, `symbol`, `algorithm`, `sarif_rule` (or `fine`), `label`, `reason`, `details`, `note` |
| `files.tsv` | Each file drawn | `project`, `group`, `candidates` (the group's size), `path`, `calls` (the number of `call` rows for the file in `recall.tsv`, the same for every build) |
| `recall.tsv` | Each call or use the first labeler lists | `project`, `build`, `path`, `line`, `kind` (`call` or a kind counted apart), `api`, `algorithm`, `covered`, `found`, `named`, `cause`, `note` |
| `second-precision.tsv` | Each call the second labeler checks | `id`, `project`, `build`, `path`, `line`, `rule`, `symbol`, `algorithm`, `sarif_rule`, `label`, `reason`, `note` |
| `second-files.tsv` | Each file the second labeler reads | `project`, `path`, `calls` |
| `second-recall.tsv` | Each call or use the second labeler lists | `project`, `path`, `line`, `kind`, `api`, `algorithm` |

`draw` fills in everything but the labels. The files depend only on the commit, so a project scanned again with a later build keeps its files, and its calls get rows in `recall.tsv` for that build.
