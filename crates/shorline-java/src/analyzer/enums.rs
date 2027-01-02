//! Names read through an enum that another file declares.
//!
//! The scan of the file with the enum works out what each of its constants
//! gives, by the rules for an enum read in its own file. So the file with the
//! call only tells which constants its name can hold, and looks up the rest.

use tree_sitter::Node;

use super::{
    Analyzer, Asked, Constants, File, Held, Imports, MAX_VALUE_HOPS, NameLeft, Outside, Pending,
    Through, field_name, is_on_this, leftmost, path_parts, tables, text,
};
use crate::declarations::{
    BodyIndex, Condition, ConditionSet, DeclarationIndex, Declarations, EnumMember, EnumNames,
    Given, GivenIndex, GivenName, MemberKind,
};
use crate::scope::{Method, Resolved, SharedEnum, VariableIndex, VariableKind, written_name};
use crate::search::{FarEnum, Meant, Search, Sources, Steps};

use std::collections::HashMap;
use std::path::Path;

/// The bytes of a method, or of a name, that take one step to read it once.
const MEMBER_BYTES_PER_STEP: usize = 8;

/// The values given to one variable that take one step to look through once.
const CHANGES_PER_STEP: usize = 8;

impl Analyzer {
    /// What the enums `shared` of the file at `path` give code of other
    /// files, each with its body.
    ///
    /// What was worked out for the calls of this file saw other files, and
    /// this must not, so `resolved` starts again.
    pub(super) fn enum_names(
        &self,
        path: &Path,
        source: &[u8],
        declarations: &Declarations,
        mut resolved: Resolved<'_>,
        imports: &Imports,
        shared: Vec<SharedEnum>,
    ) -> Vec<(BodyIndex, EnumNames)> {
        resolved.forget_calls();
        let nothing = DeclarationIndex::default();
        let search = Search::within(declarations, &nothing, source.len());
        let file = File {
            analyzer: self,
            path,
            source,
            resolved: &resolved,
            search: &search,
            table_classes: tables::table_classes(imports),
            imported_classes: imports.single_names().collect(),
        };
        let often = resolved.often_changed(CHANGES_PER_STEP);
        let given = |shared: SharedEnum| {
            let body = declarations.body(shared.home);
            let around = body.map_or(0..0, |body| body.range.clone());
            let from = often.partition_point(|(place, _)| *place < around.start);
            let to = often.partition_point(|(place, _)| *place < around.end);
            let within = often.get(from..to).unwrap_or_default();
            let changes = within.iter().map(|(_, changes)| *changes).max();
            (shared.home, file.given_by(&shared, changes.unwrap_or(0)))
        };
        shared.into_iter().map(given).collect()
    }
}

impl<'tree> File<'_, 'tree> {
    /// What the constants of `shared`, an enum of this file, give. Its code
    /// assigns no variable more than `changes` times.
    fn given_by(&self, shared: &SharedEnum, changes: usize) -> EnumNames {
        let constants = self.resolved.constants(shared.home);
        let name_of = |constant: &Node<'_>| {
            let name = constant.child_by_field_name("name");
            name.map_or_else(Box::default, |name| text(name, self.source).into())
        };
        let mut names = EnumNames {
            constants: constants.iter().map(name_of).collect(),
            is_partial: self.resolved.is_partial(),
            ..EnumNames::default()
        };
        for (member, kind) in &shared.members {
            let method = match kind {
                MemberKind::Method => self.resolved.accessor(shared.home, member),
                MemberKind::Field => None,
            };
            // Each read goes through the code of the method, and through all
            // values that a variable is given.
            let size = method
                .map_or(0, Method::size)
                .div_ceil(MEMBER_BYTES_PER_STEP)
                .saturating_add(changes / CHANGES_PER_STEP);
            let read = |held, constants| {
                let is_spent = self.search.is_spent_by(size.saturating_add(1));
                let read = || self.given_for(shared.home, held, member, *kind, constants);
                (!is_spent).then(read)?
            };
            // Which name it gives for one constant is then not worked out.
            let is_picked = constants.len() > 1
                && !self.search.is_spent_by(size)
                && method.is_some_and(|method| self.picks_by_constant(method));
            let for_constant = |constant: &Node<'tree>| {
                // What one that is not known to be made gives is not told
                // apart from what the others do.
                let is_read = !self.search.is_spent_by(1) && self.resolved.is_made_known(*constant);
                is_read.then(|| read(Held::Only(vec![*constant]), Constants::OneByOne))?
            };
            let mut by_constant: Vec<Option<Given>> = if is_picked {
                Vec::new()
            } else {
                constants.iter().map(for_constant).collect()
            };
            // One place for each of many constants takes up memory.
            if by_constant.iter().all(Option::is_none) {
                by_constant = Vec::new();
            }
            let is_told = !by_constant.is_empty() && by_constant.iter().all(Option::is_some);
            let together = (!is_told)
                .then(|| {
                    read(Held::Any, Constants::OneByOne)
                        .or_else(|| read(Held::Any, Constants::Together))
                })
                .flatten();
            // One that is left out is not read.
            if self.search.steps() == Steps::RanOut {
                break;
            }
            if together.is_some() || !by_constant.is_empty() {
                let given = EnumMember::new(by_constant, together);
                names.members.insert((member.clone(), *kind), given);
            }
        }
        names
    }

    /// What `member` of the enum with the body `home` gives for `held`.
    fn given_for(
        &self,
        home: BodyIndex,
        held: Held<Node<'tree>>,
        member: &str,
        kind: MemberKind,
        constants: Constants,
    ) -> Option<Given> {
        // Code of another file asks for it, which no place here stands for
        // but one outside every type.
        let asked = Pending::first(self.resolved.root()?);
        // What was read before does not rest on the same.
        self.search.take_assumed();
        let through = self.read_member(home, held, member, kind, asked, constants)?;
        let mut outside = Outside::default();
        let rests_on = self.resting(Some(&mut outside));
        // The last is read first.
        let start = through.next.into_iter().rev();
        let start = start.map(|next| Pending { rests_on, ..next }).collect();
        let values = self.values_of(start, Sources::All, constants, Some(&mut outside));
        if self.search.is_spent_by(outside.looked) {
            return None;
        }
        let is_open = values?.is_open || through.is_open;
        // What was noted for the last one read.
        self.resting(Some(&mut outside));
        let sizes = outside.conditions.iter().map(Condition::size);
        let size = sizes.sum::<usize>().div_ceil(MEMBER_BYTES_PER_STEP);
        if outside.conditions.len() > ConditionSet::MOST
            || self
                .search
                .is_spent_by(size.saturating_add(outside.conditions.len()))
        {
            return None;
        }
        let mut names = Vec::with_capacity(outside.names.len());
        for (name, rests_on) in outside.names {
            let name = match name {
                NameLeft::Text(text) => GivenName::Text(text.into()),
                NameLeft::Written(written) => {
                    let size = written.byte_range().len().div_ceil(MEMBER_BYTES_PER_STEP);
                    if self.search.is_spent_by(size) {
                        return None;
                    }
                    let path = written_name(written, self.source)?;
                    let is_assigned = path
                        .last()
                        .is_some_and(|name| self.resolved.assigns(name, self.source));
                    GivenName::Constant {
                        at: self.search.shared_place(&path, written.start_byte()),
                        path,
                        is_assigned,
                    }
                }
            };
            names.push((name, rests_on));
        }
        Some(Given {
            names,
            is_open,
            // The one that the code with the call takes to get here.
            hops: outside.hops.saturating_add(1),
            conditions: outside.conditions,
        })
    }

    /// Goes on to read `reading`, with what was noted until now counted for
    /// the expression before it.
    pub(super) fn go_on_to<'name>(
        &self,
        reading: Pending<'name>,
        mut outside: Option<&mut Outside<'name>>,
    ) {
        self.resting(outside.as_deref_mut());
        if let Some(outside) = outside {
            outside.look(reading);
        }
    }

    /// The conditions in `outside` that what is read now rests on, with those
    /// that the search noted for it. None without `outside`.
    pub(super) fn resting(&self, outside: Option<&mut Outside<'_>>) -> ConditionSet {
        let Some(outside) = outside else {
            return ConditionSet::default();
        };
        for condition in self.search.take_assumed() {
            outside.note(condition);
        }
        outside.noted
    }

    /// Keeps `texts`, the names that the expression read now gives, in
    /// `outside`. Gives the conditions that they rest on.
    pub(super) fn keep(
        &self,
        texts: &[String],
        mut outside: Option<&mut Outside<'_>>,
    ) -> ConditionSet {
        let rests_on = self.resting(outside.as_deref_mut());
        if let Some(outside) = outside {
            for text in texts {
                outside.keep(NameLeft::Text(text.clone()), rests_on);
            }
        }
        rests_on
    }

    /// Notes in `outside` that `field` of this file was read, when it is
    /// `static` and code of other files can set it.
    pub(super) fn note_field(
        &self,
        field: Option<VariableIndex>,
        outside: Option<&mut Outside<'_>>,
    ) {
        if let (Some(field), Some(outside)) = (field, outside)
            && self.resolved.is_static(field)
            && self.resolved.is_set_elsewhere(field)
            && let Some(declared) = self.resolved.declared(field)
        {
            outside.note(Condition::Unassigned(declared.name.as_str().into()));
        }
    }

    /// The same for the field that `given`, a name or a path, ends in.
    pub(super) fn note_name(&self, given: Node<'_>, outside: Option<&mut Outside<'_>>) {
        if let (Some(name), Some(outside)) = (field_name(given), outside) {
            outside.note(Condition::Unassigned(text(name, self.source).into()));
        }
    }

    /// Whether `given`, a name or a path with no value that this file shows,
    /// is left for other files to tell. It is then in `outside`.
    pub(super) fn leaves<'name>(
        &self,
        given: Node<'name>,
        outside: Option<&mut Outside<'name>>,
    ) -> bool {
        let Some(outside) = outside.filter(|_| self.is_outside(given)) else {
            return false;
        };
        let rests_on = self.resting(Some(outside));
        outside.keep(NameLeft::Written(given), rests_on);
        true
    }

    /// Whether `given`, a name or a path with no value that this file shows,
    /// can be a constant that other files declare: nothing but a field of
    /// this file has its name, or the first of its names.
    fn is_outside(&self, given: Node<'_>) -> bool {
        let Some(first) = leftmost(given) else {
            return false;
        };
        let Some(variable) = self.resolved.variable(first) else {
            return true;
        };
        let declared = self.resolved.declared(variable).map(|found| found.kind);
        let is_field = matches!(declared, Some(VariableKind::Constant | VariableKind::Field));
        is_field && first == given
    }

    /// The same as [`Self::through_enum`], for an enum that another file
    /// declares.
    ///
    /// A method is read only outside any other method read for what it
    /// returns. A field that other code can set is not read where this file
    /// assigns one of its name.
    pub(super) fn through_far_enum<'name>(
        &self,
        node: Node<'name>,
        reading: Pending<'name>,
        sources: Sources,
    ) -> Option<Through<'name>>
    where
        'tree: 'name,
    {
        if sources != Sources::All || !self.search.reads_enums() {
            return None;
        }
        let asked = Asked::read(node)?;
        let member = text(asked.member, self.source);
        let (of, held) = self.held_far(asked.object, reading)?;
        let only = match &held {
            Held::Any => None,
            Held::Only(constants) => Some(constants.as_slice()),
        };
        let assigns = |name: &str| self.resolved.assigns(name, self.source);
        let names = self
            .search
            .far_names(&of, only, &member, asked.kind, &assigns)?;
        if reading.hops.saturating_add(names.hops) > MAX_VALUE_HOPS {
            return None;
        }
        let is_read = match asked.kind {
            MemberKind::Method => member == "name" || reading.calls == super::Calls::Follow,
            MemberKind::Field => !names.is_open || !assigns(&member),
        };
        is_read.then(|| Through {
            names: names.texts,
            is_open: names.is_open,
            ..Through::default()
        })
    }

    /// The enum of another file whose constants `object` holds, and the names
    /// of those it can hold. [`Self::held`] tells how that is worked out.
    fn held_far<'name>(
        &self,
        object: Node<'name>,
        used: Pending<'name>,
    ) -> Option<(FarEnum, Held<String>)>
    where
        'tree: 'name,
    {
        let object = super::unwrapped(object);
        if let Some((of, constant)) = self.far_constant(object) {
            return Some((of, Held::Only(vec![constant])));
        }
        let Meant::Variable(variable) = self.meant(object)? else {
            return None;
        };
        let (path, place) = self.resolved.type_held(variable, self.source)?;
        let home = self.search.far_enum(&path, place)?;
        let constant_at = |node| match self.far_constant(node) {
            Some((of, constant)) => Some((of == home).then_some(constant)),
            None => self.enum_constant(node).map(|_| None),
        };
        let held = self.constants_held(object, used, constant_at)?;
        Some((home, held))
    }

    /// The constant of an enum of another file that a plain name or a path
    /// such as `Suite.NEW` is sure to mean, by its name.
    fn far_constant(&self, given: Node<'_>) -> Option<(FarEnum, String)> {
        let first = leftmost(given).filter(|_| !is_on_this(given))?;
        let (types, name) = match given.kind() {
            "identifier" => (
                Vec::new(),
                text(field_name(given)?, self.source).into_owned(),
            ),
            "field_access" => path_parts(given, self.source)?,
            _ => return None,
        };
        let nearest = self.resolved.nearest(first);
        let of = self
            .search
            .far_constant(&types, &name, first.start_byte(), nearest)?;
        Some((of, name))
    }
}

impl EnumMember {
    /// The member that gives `by_constant` for each constant.
    fn new(by_constant: Vec<Option<Given>>, together: Option<Given>) -> Self {
        let mut known: HashMap<Given, GivenIndex> = HashMap::new();
        let mut index_of = |given| {
            let next = GivenIndex(known.len());
            *known.entry(given).or_insert(next)
        };
        let by_constant = by_constant
            .into_iter()
            .map(|given| given.map(&mut index_of))
            .collect();
        let mut given: Vec<(Given, GivenIndex)> = known.into_iter().collect();
        given.sort_unstable_by_key(|(_, index)| index.0);
        Self {
            given: given.into_iter().map(|(given, _)| given).collect(),
            by_constant,
            together,
        }
    }
}

impl<'tree> Outside<'tree> {
    /// Counts `reading` as looked at, and starts on it.
    fn look(&mut self, reading: Pending<'tree>) {
        self.looked = self.looked.saturating_add(1);
        self.hops = self.hops.max(reading.hops);
        self.noted = reading.rests_on;
    }

    /// Notes that what is read now rests on `condition`.
    fn note(&mut self, condition: Condition) {
        let known = self.conditions.iter().position(|known| *known == condition);
        let place = known.unwrap_or(self.conditions.len());
        // One past the most shows that there are too many.
        if place > ConditionSet::MOST {
            return;
        }
        if known.is_none() {
            self.conditions.push(condition);
        }
        self.noted = self
            .noted
            .with(ConditionSet::only(place).unwrap_or_default());
    }

    /// Adds `name`, which rests on `rests_on`, unless it is there with no more
    /// than that.
    fn keep(&mut self, name: NameLeft<'tree>, rests_on: ConditionSet) {
        let is_known = self
            .names
            .iter()
            .any(|(known, on)| *known == name && on.is_within(rests_on));
        if !is_known {
            self.names.push((name, rests_on));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use shorline_core::Finding;

    use crate::declarations::{BodyIndex, MemberKind};
    use crate::search::tests::{read, scan_first};
    use crate::{Analyzer, ClassFiles, DeclarationIndex};

    /// A file of the package `org.harborline.docks` with a class `Seal` that
    /// has `members`, after `imports`.
    fn seal(imports: &str, members: &str) -> String {
        format!(
            "package org.harborline.docks;\nimport java.security.MessageDigest;\n{imports}\n\
             class Seal {{\n{members}\n}}\n"
        )
    }

    /// A public enum `Suite` of the package `package`, with `constants`, each
    /// given one text, and `members`.
    fn suite(package: &str, constants: &str, members: &str) -> String {
        format!(
            "package {package};\npublic enum Suite {{ {constants};\npublic final String text;\n\
             Suite(String text) {{ this.text = text; }}\n\
             public String text() {{ return text; }}\n{members} }}\n"
        )
    }

    const DOCKS: &str = "org.harborline.docks";
    const ANY: &str = "void a(Suite s) { MessageDigest.getInstance(s.text()); }";
    const TWO: &str = r#"OLD("MD5"), NEW("SHA-256")"#;

    /// What [`ANY`] reads beside `files`.
    fn any(files: &[(&str, &str)]) -> String {
        let seal = seal("", ANY);
        read(&[&[("Seal.java", seal.as_str())], files].concat())
    }

    #[test]
    fn an_enum_is_found_as_a_class_with_a_constant_is() {
        let quay = suite("org.harborline.quay", TWO, "");
        for imports in [
            "import org.harborline.quay.Suite;",
            "import org.harborline.quay.*;",
        ] {
            let seal = seal(imports, ANY);
            let files = [("Seal.java", &*seal), ("quay/Suite.java", &*quay)];
            assert_eq!(read(&files), "MD5 SHA-256", "{imports}");
        }
        let written = seal(
            "import static org.harborline.quay.Suite.NEW;",
            "void a(org.harborline.quay.Suite s) { MessageDigest.getInstance(s.text()); }\n\
             void b() { MessageDigest.getInstance(NEW.text()); }\n\
             void c() { MessageDigest.getInstance(org.harborline.quay.Suite.OLD.text); }",
        );
        let files = [("Seal.java", &*written), ("quay/Suite.java", &*quay)];
        assert_eq!(read(&files), "MD5 SHA-256 SHA-256 MD5");
        // Nothing says that this is the one.
        assert_eq!(any(&[("quay/Suite.java", &quay)]), "unknown");
        // That of the file's own package goes first.
        let docks = suite(DOCKS, r#"ONLY("SHA-1")"#, "");
        let both = [("Suite.java", &*docks), ("quay/Suite.java", &*quay)];
        assert_eq!(any(&both), "SHA-1");
    }

    #[test]
    fn an_enum_in_another_type_is_read_through_it() {
        let parts = "{ enum Suite { OLD(\"MD5\"), NEW(\"SHA-256\"); final String text;\n\
                     Suite(String text) { this.text = text; } String text() { return text; } } }";
        let call = "void a(Dock.Suite s) { MessageDigest.getInstance(s.text()); }";
        for (header, members, expected) in [
            ("class Dock", call, "MD5 SHA-256"),
            ("interface Dock", call, "MD5 SHA-256"),
            ("class Dock", ANY, "unknown"),
        ] {
            let dock = format!("package org.harborline.docks;\n{header} {parts}");
            let seal = seal("", members);
            let files = [("Seal.java", &*seal), ("Dock.java", &*dock)];
            assert_eq!(read(&files), expected, "{header} {members}");
        }
        // No code of another file can name a `private` one.
        let dock = format!("package org.harborline.docks;\nclass Dock {parts}");
        let dock = dock.replace("{ enum", "{ private enum");
        let seal = seal("", call);
        let files = [("Seal.java", &*seal), ("Dock.java", &*dock)];
        assert_eq!(read(&files), "unknown");
    }

    #[test]
    fn two_enums_of_one_name_are_read_where_they_give_the_same() {
        let first = suite(DOCKS, TWO, "");
        // One more member, which is not asked for.
        let same = suite(
            DOCKS,
            r#"OLD("MD5"), NEW("SHA-256")"#,
            "String other() { return \"MD2\"; }",
        );
        let turned = suite(
            DOCKS,
            r#"NEW(Suite.LAST), OLD("MD5")"#,
            "static final String LAST = \"SHA-256\";",
        );
        let other = suite(DOCKS, r#"OLD("MD5"), NEW("SHA-512")"#, "");
        let more = suite(DOCKS, r#"OLD("MD5"), NEW("SHA-256"), LAST("SHA-1")"#, "");
        for (second, expected) in [
            (&same, "MD5 SHA-256"),
            // In another order, and with another number of names to follow.
            (&turned, "MD5 SHA-256"),
            (&other, "unknown"),
            (&more, "unknown"),
        ] {
            let files = [("a/Suite.java", &*first), ("b/Suite.java", second)];
            assert_eq!(any(&files), expected, "{second}");
            let seal = seal(
                "",
                "void a() { MessageDigest.getInstance(Suite.OLD.text); }",
            );
            let files = [&[("Seal.java", &*seal)], &files[..]].concat();
            assert_eq!(read(&files), "MD5", "{second}");
        }
    }

    #[test]
    fn a_constant_of_another_file_that_the_enum_is_given_is_looked_up() {
        let given = suite(DOCKS, r#"OLD(Names.OLD), NEW("SHA-256")"#, "");
        let names =
            |field: &str| format!("package org.harborline.docks;\nclass Names {{ {field} }}");
        for (field, expected) in [
            ("static final String OLD = \"MD5\";", "MD5 SHA-256"),
            (
                "static final String OLD = LAST; static final String LAST = \"SHA-1\";",
                "SHA-1 SHA-256",
            ),
            ("static String OLD = \"MD5\";", "MD5? SHA-256?"),
            ("static final String OLD = pick();", "SHA-256?"),
            ("static final int OLD = 1;", "SHA-256?"),
            ("", "SHA-256?"),
        ] {
            let files = [("Suite.java", &*given), ("Names.java", &*names(field))];
            assert_eq!(any(&files), expected, "{field}");
        }
        // The constant written out is not open for another's sake.
        let seal = seal(
            "",
            "void a() { MessageDigest.getInstance(Suite.NEW.text()); }",
        );
        let files = [("Seal.java", &*seal), ("Suite.java", &*given)];
        assert_eq!(read(&files), "SHA-256");
        // It is looked up where the enum is, not where the call is.
        let quay = suite("org.harborline.quay", "OLD(Names.OLD)", "");
        let near = names("static final String OLD = \"MD5\";");
        let far = names("static final String OLD = \"SHA-1\";").replace("docks", "quay");
        let call = self::seal("import org.harborline.quay.Suite;", ANY);
        let files = [
            ("Seal.java", &*call),
            ("Names.java", &*near),
            ("quay/Suite.java", &*quay),
            ("quay/Names.java", &*far),
        ];
        assert_eq!(read(&files), "SHA-1");
    }

    #[test]
    fn a_constant_of_a_library_that_the_enum_is_given_is_read() {
        let given = suite(DOCKS, "ONLY(KeyProperties.DIGEST_SHA256)", "");
        let import = "import android.security.keystore.KeyProperties;\npublic enum";
        let given = given.replace("public enum", import);
        assert_eq!(any(&[("Suite.java", &given)]), "SHA-256");
    }

    #[test]
    fn a_member_that_other_files_can_change_the_meaning_of_gives_no_plain_name() {
        // `Named` may declare a `LAST` of its own, which then goes first.
        let members = "static final String LAST = \"MD5\";";
        let given = suite(DOCKS, "ONLY(Dock.LAST)", "");
        let dock = format!("package org.harborline.docks;\nclass Dock {{ {members} }}");
        assert_eq!(any(&[("Suite.java", &given), ("Dock.java", &dock)]), "MD5");
        let inner = "package org.harborline.docks;\nclass Dock extends Named {\n\
                     static final String LAST = \"MD5\";\n\
                     enum Suite { ONLY(LAST); final String text;\n\
                     Suite(String text) { this.text = text; } }\n}";
        let seal = seal(
            "",
            "void a(Dock.Suite s) { MessageDigest.getInstance(s.text); }",
        );
        let named = "package org.harborline.docks;\nclass Named { }";
        let files = [
            ("Seal.java", &*seal),
            ("Dock.java", inner),
            ("Named.java", named),
        ];
        assert_eq!(read(&files), "MD5");
        // An enum that takes the name from an interface.
        let inherits = suite(DOCKS, "ONLY(LAST)", "");
        let inherits = inherits.replace("enum Suite", "enum Suite implements Named");
        let named = "package org.harborline.docks;\ninterface Named { String LAST = \"SHA-1\"; }";
        let files = [("Suite.java", &*inherits), ("Named.java", named)];
        assert_eq!(any(&files), "SHA-1");
    }

    #[test]
    fn a_method_that_an_interface_declares_is_not_read() {
        let named = "package org.harborline.docks;\n\
                     interface Named { default String kind() { return \"MD5\"; } }";
        let given = suite(DOCKS, TWO, "").replace("enum Suite", "enum Suite implements Named");
        let seal = seal(
            "",
            "void a(Suite s) { MessageDigest.getInstance(s.kind()); }\n\
             void b(Named s) { MessageDigest.getInstance(s.kind()); }\n\
             void c(Suite s) { MessageDigest.getInstance(s.text()); }",
        );
        let files = [
            ("Seal.java", &*seal),
            ("Suite.java", &*given),
            ("Named.java", named),
        ];
        assert_eq!(read(&files), "unknown unknown MD5 SHA-256");
    }

    #[test]
    fn constants_with_a_body_give_only_their_own_names() {
        let given = suite(DOCKS, r#"MD5("x") { }, SHA1("y")"#, "");
        let seal = seal(
            "",
            "void a(Suite s) { MessageDigest.getInstance(s.text()); }\n\
             void b(Suite s) { MessageDigest.getInstance(s.name()); }\n\
             void c() { MessageDigest.getInstance(Suite.MD5.name()); }",
        );
        let files = [("Seal.java", &*seal), ("Suite.java", &*given)];
        assert_eq!(read(&files), "unknown MD5 SHA-1 MD5");
    }

    #[test]
    fn more_names_than_a_call_can_have_are_left_out() {
        let names = [
            "MD2", "MD5", "SHA-1", "SHA-224", "SHA-256", "SHA-384", "SHA-512", "SHA3-256",
            "SHA3-512",
        ];
        let constants = |count: usize| {
            let constants = names.iter().enumerate().take(count);
            let constants = constants.map(|(index, name)| format!("K{index}(\"{name}\")"));
            constants.collect::<Vec<_>>().join(", ")
        };
        let eight = suite(DOCKS, &constants(8), "");
        assert_eq!(any(&[("Suite.java", &eight)]), names[..8].join(" "));
        let nine = suite(DOCKS, &constants(9), "");
        assert_eq!(any(&[("Suite.java", &nine)]), "unknown");
        let seal = seal(
            "",
            "void a() { MessageDigest.getInstance(Suite.K8.text()); }\n\
             void b(Suite s) { MessageDigest.getInstance(s.name()); }",
        );
        let files = [("Seal.java", &*seal), ("Suite.java", &*nine)];
        assert_eq!(read(&files), "SHA3-512 unknown");
        // A name that two of them give counts once.
        let twice = format!("{}, LAST(\"MD5\")", constants(8));
        let twice = suite(DOCKS, &twice, "");
        assert_eq!(any(&[("Suite.java", &twice)]), names[..8].join(" "));
    }

    #[test]
    fn a_field_that_any_code_can_set_gives_defaults() {
        let given = suite(DOCKS, TWO, "").replace("public final String", "public String");
        let call = "void a(Suite s) { MessageDigest.getInstance(s.text); }";
        for (members, expected) in [
            (call.to_owned(), "MD5? SHA-256?"),
            // What the file itself sets it to is another name it can have.
            (
                format!("{call}\nvoid b(Suite s) {{ s.text = \"SHA-1\"; }}"),
                "unknown",
            ),
            (
                format!("{call}\nvoid b(Suite s) {{ s.other = \"SHA-1\"; }}"),
                "MD5? SHA-256?",
            ),
        ] {
            let seal = seal("", &members);
            let files = [("Seal.java", &*seal), ("Suite.java", &*given)];
            assert_eq!(read(&files), expected, "{members}");
        }
    }

    #[test]
    fn a_name_that_takes_too_many_steps_through_both_files_is_left_out() {
        let chain = |count: usize| {
            let names: Vec<String> = (1..count)
                .map(|index| format!("static final String N{index} = N{};\n", index - 1))
                .collect();
            let names = names.concat();
            format!(
                "package org.harborline.docks;\nclass Names {{ static final String N0 = \"MD5\";\n{names} }}"
            )
        };
        let given = suite(DOCKS, "ONLY(Names.N3)", "");
        let seal = |locals: usize| {
            let names: Vec<String> = (1..locals)
                .map(|index| format!("String t{index} = t{};\n", index - 1))
                .collect();
            let names = names.concat();
            seal(
                "",
                &format!(
                    "void a() {{ String t0 = Suite.ONLY.text();\n{names}MessageDigest.getInstance(t{}); }}",
                    locals - 1
                ),
            )
        };
        let names = chain(4);
        let results: Vec<String> = (1..8)
            .map(|locals| {
                let seal = seal(locals);
                read(&[
                    ("Seal.java", &seal),
                    ("Suite.java", &given),
                    ("Names.java", &names),
                ])
            })
            .collect();
        // As many as in one file.
        let one = |locals: usize| {
            let given = given.replace("package org.harborline.docks;", "");
            let both = seal(locals) + &given.replace("public enum", "enum");
            read(&[("Seal.java", &both), ("Names.java", &names)])
        };
        let near: Vec<String> = (1..8).map(one).collect();
        assert_eq!(results, near);
        assert!(near.contains(&"MD5".to_owned()) && near.contains(&"unknown".to_owned()));
    }

    #[test]
    fn what_an_enum_gives_its_own_file_does_not_depend_on_others() {
        // The file with the enum has a call too, and both read the same.
        let given = suite(DOCKS, TWO, "").replace(
            "public String text()",
            "static void own(Suite s) throws Exception {\n\
             java.security.MessageDigest.getInstance(s.text()); }\npublic String text()",
        );
        let seal = seal("", ANY);
        let files = [("Suite.java", &*given), ("Seal.java", &*seal)];
        assert_eq!(read(&files), "MD5 SHA-256");
        assert_eq!(any(&[("Suite.java", &given)]), "MD5 SHA-256");
    }

    #[test]
    fn nothing_is_kept_for_each_constant_when_none_can_be_told() {
        // A second constructor fits each constant as well as the first.
        let unmade = suite(DOCKS, TWO, "Suite(Object text) { this.text = null; }");
        let picked = suite(
            DOCKS,
            TWO,
            "String kind() { return this == OLD ? \"MD2\" : text; }",
        );
        for (given, member, kept) in [
            (&unmade, "text", 0),
            (&picked, "kind", 0),
            (&picked, "text", 2),
        ] {
            let scan = scan_first(&[("Suite.java", given)]);
            let bodies = (0..).map_while(|at| scan.declarations.body(BodyIndex(at)));
            let names = bodies.filter_map(|body| body.enum_names.as_deref());
            let key = (member.into(), MemberKind::Method);
            let counts = names.filter_map(|names| names.members.get(&key));
            let counts: Vec<usize> = counts.map(|member| member.by_constant.len()).collect();
            assert_eq!(counts, [kept], "{member} {given}");
        }
        assert_eq!(any(&[("Suite.java", &unmade)]), "unknown");
    }

    /// `count` constants, each with what `given` gives for its number.
    fn numbered(count: usize, given: impl Fn(usize) -> String) -> String {
        let constants = (0..count).map(|number| format!("K{number}({})", given(number)));
        constants.collect::<Vec<_>>().join(", ")
    }

    #[test]
    fn constants_that_give_the_same_are_kept_once() {
        let mode = "enum Mode { A(\"MD5\"), B(\"SHA-1\"); final String text;\n\
                    Mode(String text) { this.text = text; } }";
        let suite = |header: &str| {
            let held = ["Mode.A", "Mode.B"];
            format!(
                "package org.harborline.docks;\nenum Suite {header} {{ {};\nfinal Mode mode;\n\
                 Suite(Mode mode) {{ this.mode = mode; }}\n\
                 String text() {{ return mode.text; }} }}\n{mode}",
                numbered(50, |number| held[number % 2].to_owned())
            )
        };
        for header in ["", "implements Named"] {
            let scan = scan_first(&[("Suite.java", &suite(header))]);
            let bodies = (0..).map_while(|at| scan.declarations.body(BodyIndex(at)));
            let names = bodies.filter_map(|body| body.enum_names.as_deref());
            let key = ("text".into(), MemberKind::Method);
            let members = names.filter_map(|names| names.members.get(&key));
            let counts: Vec<_> = members
                .map(|member| (member.given.len(), member.by_constant.len()))
                .collect();
            assert_eq!(counts, [(2, 50)], "{header}");
        }
    }

    #[test]
    fn a_name_inside_a_method_with_a_type_of_its_own_is_looked_up_there() {
        let given = "package org.harborline.docks;\nenum Suite { ONLY;\n\
                     String text() { class Names extends Base { } return Names.SEAL; } }";
        let class = |name: &str, text: &str| {
            format!(
                "package org.harborline.docks;\n\
                 class {name} {{ static final String SEAL = \"{text}\"; }}"
            )
        };
        let files = [
            ("Suite.java", given),
            ("Names.java", &class("Names", "MD5")),
            ("Base.java", &class("Base", "SHA-1")),
        ];
        assert_eq!(any(&files), "SHA-1");
    }

    #[test]
    fn many_calls_to_an_enum_with_many_constants_are_all_read() {
        let digests = ["\"MD5\"", "\"SHA-1\""];
        let fields = numbered(200, |_| String::new()).replace("()", " = \"MD5\"");
        let names = format!(
            "package org.harborline.docks;\nclass Names {{ static final String {fields}; }}"
        );
        let calls: Vec<String> = (0..50)
            .map(|call| format!("void a{call}(Suite s) {{ MessageDigest.getInstance(s.text()); }}"))
            .collect();
        let own = "void own() { MessageDigest.getInstance(\"SHA-\" + \"256\"); }\n";
        let seal = seal("", &format!("{own}{}", calls.join("\n")));
        for (constants, expected) in [
            (
                numbered(2_000, |number| digests[number % 2].to_owned()),
                " MD5 SHA-1",
            ),
            // No two of these are known to give the same before they are
            // looked up.
            (numbered(200, |number| format!("Names.K{number}")), " MD5"),
        ] {
            let given = suite(DOCKS, &constants, "");
            let files = [
                ("Seal.java", &*seal),
                ("Suite.java", &*given),
                ("Names.java", &*names),
            ];
            let all = format!("SHA-256{}", expected.repeat(50));
            assert_eq!(read(&files), all);
        }
    }

    #[test]
    fn an_enum_that_takes_too_many_steps_costs_no_other_call_its_name() {
        // Each constant has a name of its own to look up, all with one text.
        let beside = |count: usize| {
            let given = suite(
                DOCKS,
                &numbered(count, |number| format!("Names.N{number}")),
                "",
            );
            let fields: String = (0..count)
                .map(|number| format!("static final String N{number} = \"MD5\";"))
                .collect::<Vec<_>>()
                .join("\n");
            let names = format!(
                "package org.harborline.docks;\nclass Names {{ static String OPEN = \"SHA-1\";\n{fields} }}"
            );
            let seal = seal(
                "import android.security.keystore.KeyProperties;",
                &format!(
                    "{ANY}\n\
                     void b() {{ MessageDigest.getInstance(\"SHA-\" + \"256\"); }}\n\
                     void c() {{ MessageDigest.getInstance(KeyProperties.DIGEST_SHA384); }}\n\
                     void d() {{ MessageDigest.getInstance(Names.OPEN); }}"
                ),
            );
            read(&[
                ("Seal.java", &seal),
                ("Suite.java", &given),
                ("Names.java", &names),
            ])
        };
        assert_eq!(beside(20), "MD5 SHA-256 SHA-384 SHA-1?");
        assert_eq!(beside(2_000), "unknown SHA-256 SHA-384 SHA-1?");
    }

    #[test]
    fn what_an_enum_needs_is_sought_when_the_steps_run_out() {
        let constants = numbered(1_500, |number| match number {
            0 => "\"MD5\"".to_owned(),
            _ => format!("Names.N{number}"),
        });
        let given = suite(DOCKS, &constants, "");
        let seal = seal(
            "",
            &format!("{ANY}\nvoid b() {{ MessageDigest.getInstance(Suite.K0.text()); }}"),
        );
        let files = [("Seal.java", &*seal), ("Suite.java", &*given)];
        // The steps ran out, or the second would be MD5.
        assert_eq!(read(&files), "unknown unknown");
        let sought = scan_first(&files).sought;
        let names = || Ok(b"class Names { }".to_vec());
        let found = Analyzer::new()
            .unwrap()
            .declarations(Path::new("Names.java"), &sought, names);
        assert!(found.is_some());
    }

    #[test]
    fn an_enum_beside_code_that_takes_too_many_steps_is_read() {
        // Each call looks for its name in all the classes that one extends.
        let classes: String = (0..60)
            .map(|class| format!("class C{class} extends C{} {{ }}", class + 1))
            .collect::<Vec<_>>()
            .join("\n");
        let calls: String = (0..300)
            .map(|call| {
                format!(
                    "Object q{call} = new C{}() {{ void a() {{ MessageDigest.getInstance(Z{call}); }} }};",
                    call % 50
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let given = format!(
            "{}\n{classes}\nclass C60 {{ }}\nclass Dock {{\n{calls}\n\
             void last() {{ MessageDigest.getInstance(\"SHA-\" + \"256\"); }} }}",
            suite(DOCKS, TWO, "")
        );
        let given = given.replacen('\n', "\nimport java.security.MessageDigest;\n", 1);
        // The steps ran out there, or the last call would be SHA-256.
        let own = read(&[("Suite.java", &given)]);
        assert!(own.ends_with(" unknown"), "{own}");
        assert_eq!(any(&[("Suite.java", &given)]), "MD5 SHA-256");
    }

    /// What the calls of a class `Seal` with `members` read, with `given`, an
    /// enum and what stands around it, in the same file and in another.
    fn near_and_far(given: &str, members: &str, others: &[(&str, &str)]) -> [String; 2] {
        let package = "package org.harborline.docks;\n";
        let star = "import android.security.keystore.*;\n";
        let seal = format!(
            "class Seal {{\n{} }}\n",
            members.replace("hash(", "java.security.MessageDigest.getInstance(")
        );
        let both = format!("{package}{star}{seal}{given}");
        let alone = format!("{package}{seal}");
        let given = format!("{package}{star}{given}");
        let others: Vec<(&str, String)> = others
            .iter()
            .map(|(path, source)| (*path, format!("{package}{source}")))
            .collect();
        let others = others.iter().map(|(path, source)| (*path, &**source));
        let near: Vec<_> = [("Seal.java", &*both)]
            .into_iter()
            .chain(others.clone())
            .collect();
        let far = [("Seal.java", &*alone), ("Suite.java", &*given)];
        let far: Vec<_> = far.into_iter().chain(others).collect();
        [read(&near), read(&far)]
    }

    /// An enum `Suite` with `constants`, after `header`, whose method `text`
    /// does `returns`, with `members` after it.
    fn alone(header: &str, constants: &str, returns: &str, members: &str) -> String {
        format!(
            "enum Suite {header} {{ {constants}; final String text;\n\
             Suite(String text) {{ this.text = text; }}\n\
             String text() {{ {returns} }}\n{members} }}\n"
        )
    }

    #[test]
    fn an_enum_reads_the_same_in_its_own_file_and_in_another() {
        const ANY: &str = "void a(Suite s) { hash(s.text()); }";
        let plain = |constants| alone("", constants, "return text;", "");
        let eight = r#"A("MD2"), B("MD5"), C("SHA-1"), D("SHA-224"), E("SHA-256"), F("SHA-384"), G("SHA-512"), H("MD2")"#;
        let branches = r#"if (this == A) return "MD5";"#.repeat(9);
        for (given, members, expected) in [
            // A constant of its own file.
            (
                alone(
                    "",
                    "OLD(Suite.LAST), NEW(Rest.LAST)",
                    "return text;",
                    "static final String LAST = \"MD5\";",
                ) + "class Rest { static final String LAST = \"SHA-1\"; }",
                ANY,
                "MD5 SHA-1",
            ),
            // A method that can give another name.
            (
                alone(
                    "",
                    TWO,
                    "return text == null ? System.getProperty(\"text\") : text;",
                    "",
                ),
                ANY,
                "MD5? SHA-256?",
            ),
            // One that picks it by the constant.
            (
                alone("", TWO, "return this == OLD ? \"MD2\" : text;", ""),
                "void a(Suite s) { hash(s.text()); }\n\
                 void b() { hash(Suite.NEW.text()); }",
                "MD2 MD5 SHA-256 unknown",
            ),
            // One with more to look at than can be read for each constant.
            (
                alone("", eight, &format!("{branches} return text;"), ""),
                ANY,
                "MD5 MD2 SHA-1 SHA-224 SHA-256 SHA-384 SHA-512",
            ),
            // The other names of the call stay when there are too many.
            (
                plain(eight),
                "void a(Suite s, int b) {\n\
                 hash(b == 0 ? \"SHA3-256\" : b == 1 ? \"SHA3-512\" : s.text()); }",
                "SHA3-256? SHA3-512?",
            ),
            // No code can set a `final` field of it.
            (
                plain(TWO),
                "String text; void a() { text = \"MD2\"; hash(Suite.NEW.text); }",
                "SHA-256",
            ),
        ] {
            let [near, far] = near_and_far(&given, members, &[]);
            assert_eq!(near, expected, "{given} {members}");
            assert_eq!(far, expected, "far: {given} {members}");
        }
    }

    #[test]
    fn a_name_that_the_enum_may_get_from_elsewhere_is_looked_up_there() {
        const DOCK: &str = "void a(Dock.Suite s) { hash(s.text()); }";
        let in_dock = |field: &str, header, constants| {
            let suite = alone(header, constants, "return text;", "");
            format!("class Dock {{ {field}\n{suite} }}")
        };
        let last = "static final String LAST = \"MD5\";";
        let inherits = in_dock(last, "implements Named", "ONLY(LAST)");
        let library = alone("", "ONLY(KeyProperties.DIGEST_SHA256)", "return text;", "");
        for (given, members, other, expected) in [
            // The interface goes before the class around the enum.
            (
                &inherits,
                DOCK,
                ("Named.java", "interface Named { }"),
                "MD5",
            ),
            (
                &inherits,
                DOCK,
                ("Named.java", "interface Named { String LAST = \"SHA-1\"; }"),
                "unknown",
            ),
            // `Names` is a field here, not the class.
            (
                &in_dock(
                    "static final Quay Names = new Quay();",
                    "",
                    "ONLY(Names.LAST)",
                ),
                DOCK,
                (
                    "Names.java",
                    "class Names { static final String LAST = \"MD5\"; }",
                ),
                "unknown",
            ),
            // A class of the package goes before one of a library.
            (
                &library,
                "void a(Suite s) { hash(s.text()); }",
                (
                    "KeyProperties.java",
                    "class KeyProperties { static final String DIGEST_SHA256 = \"MD5\"; }",
                ),
                "MD5",
            ),
            (
                &library,
                "void a(Suite s) { hash(s.text()); }",
                ("Names.java", "class Names { }"),
                "SHA-256",
            ),
            // A text that is no name hides none.
            (
                &alone("", "OLD(Names.LAST), NEW(\"SHA-256\")", "return text;", ""),
                "void a(Suite s) { hash(s.text()); }",
                (
                    "Names.java",
                    "class Names { static final String LAST = \"\"; }",
                ),
                "SHA-256?",
            ),
        ] {
            let [near, far] = near_and_far(given, members, &[other]);
            assert_eq!(near, expected, "{given} {other:?}");
            assert_eq!(far, expected, "far: {given} {other:?}");
        }
    }

    #[test]
    fn what_a_call_in_the_file_of_the_enum_finds_is_not_what_others_get() {
        // Seen alone, `Named` may have a `set` too, and call this one.
        let given = |own: &str| {
            format!(
                "enum Suite implements Named {{ {TWO}; private String text;\n\
                 Suite(String text) {{ this.text = text; }}\n\
                 private void set(String text) {{ this.text = text; }}\n\
                 void reset() {{ set(\"SHA-1\"); }}\n{own}\n\
                 String text() {{ return text; }} }}"
            )
        };
        let own = "static void own(Suite s) throws Exception {\n\
                   java.security.MessageDigest.getInstance(s.text()); }";
        let any = "void a(Suite s) { hash(s.text()); }";
        let named = [("Named.java", "interface Named { }")];
        for own in ["", own] {
            let [_, far] = near_and_far(&given(own), any, &named);
            assert_eq!(far, "MD5? SHA-256?", "{own}");
        }
    }

    #[test]
    fn an_enum_or_a_constant_that_one_of_two_copies_lacks_is_not_read() {
        let given = suite(DOCKS, TWO, "");
        let less = suite(DOCKS, r#"OLD("MD5")"#, "");
        let new = seal(
            "",
            "void a() { MessageDigest.getInstance(Suite.NEW.text()); }",
        );
        let files = [
            ("Seal.java", &*new),
            ("a/Suite.java", &*given),
            ("b/Suite.java", &*less),
        ];
        assert_eq!(read(&files[..2]), "SHA-256");
        assert_eq!(read(&files), "unknown");

        let inner = alone("", TWO, "return text;", "");
        let dock = format!("package org.harborline.docks;\nclass Dock {{ {inner} }}");
        let empty = "package org.harborline.docks;\nclass Dock { }";
        let any = seal(
            "",
            "void a(Dock.Suite s) { MessageDigest.getInstance(s.text()); }",
        );
        let files = [
            ("Seal.java", &*any),
            ("a/Dock.java", &*dock),
            ("b/Dock.java", empty),
        ];
        assert_eq!(read(&files[..2]), "MD5 SHA-256");
        assert_eq!(read(&files), "unknown");
    }

    #[test]
    fn a_table_of_an_enum_is_read_where_its_class_is_sure() {
        let given = |import: &str| {
            let members = "static final Map<String, String> NAMES = Map.of(\"a\", \"MD5\");";
            let suite = alone(
                "",
                "ONLY(\"a\")",
                "return NAMES.get(System.getProperty(\"kind\"));",
                members,
            );
            format!("package org.harborline.docks;\nimport java.util.{import};\n{suite}")
        };
        let own = "package org.harborline.docks;\nclass Map { }";
        for import in ["Map", "*"] {
            let given = given(import);
            assert_eq!(any(&[("Suite.java", &given)]), "MD5", "{import}");
            let files = [("Suite.java", &*given), ("Map.java", own)];
            // Java takes that of the package only for `*`.
            assert_eq!(any(&files), "unknown", "{import}");
        }

        // What the enum inherits goes before what its file imports.
        let inherits = given("Map").replace("enum Suite", "enum Suite implements Named");
        for (members, expected) in [
            ("", "MD5"),
            ("class Map { }", "unknown"),
            ("Quay Map = new Quay();", "unknown"),
            ("class List { }", "MD5"),
        ] {
            let named = format!("package org.harborline.docks;\ninterface Named {{ {members} }}");
            let files = [("Suite.java", &*inherits), ("Named.java", &*named)];
            assert_eq!(any(&files), expected, "{members}");
        }
        // No file of the tree declares it.
        let outside = inherits.replace("Named", "java.io.Serializable");
        assert_eq!(any(&[("Suite.java", &outside)]), "MD5");

        // Only the constant that reads the table depends on its class.
        let mixed = alone(
            "",
            "OLD(NAMES.get(System.getProperty(\"kind\"))), NEW(\"SHA-256\")",
            "return text;",
            "static final Map<String, String> NAMES = Map.of(\"a\", \"MD5\");",
        );
        let mixed = format!("package org.harborline.docks;\nimport java.util.*;\n{mixed}");
        assert_eq!(any(&[("Suite.java", &mixed)]), "MD5 SHA-256");
        let files = [("Suite.java", &*mixed), ("Map.java", own)];
        assert_eq!(any(&files), "SHA-256?");
    }

    #[test]
    fn a_field_that_a_file_assigns_gives_an_enum_no_name() {
        const SET: &str = "static void set() { Names.KIND = \"SHA-1\"; }";
        const OTHER: &str = "static void set() { Names.OTHER = \"SHA-1\"; }";
        let names = |modifiers: &str| {
            format!(
                "package org.harborline.docks;\nclass Names {{ {modifiers} String KIND = \"MD5\"; }}"
            )
        };
        let constants = r#"OLD(Names.KIND), NEW("SHA-256")"#;
        for (modifiers, by_call, by_enum, expected) in [
            ("static", "", "", "MD5? SHA-256?"),
            ("static", OTHER, OTHER, "MD5? SHA-256?"),
            ("static", SET, "", "SHA-256?"),
            ("static", "", SET, "SHA-256?"),
            ("static final", SET, SET, "MD5 SHA-256"),
        ] {
            let names = names(modifiers);
            let given = suite(DOCKS, constants, by_enum);
            let seal = seal("", &format!("{ANY}\n{by_call}"));
            let files = [
                ("Seal.java", &*seal),
                ("Suite.java", &*given),
                ("Names.java", &*names),
            ];
            let case = format!("{modifiers} {by_call} {by_enum}");
            assert_eq!(read(&files), expected, "{case}");
        }

        // A field that the file with the enum declares.
        for (field, returned, by_call, expected) in [
            ("static", "Names.KIND", "", "MD5?"),
            ("static", "Names.KIND", OTHER, "MD5?"),
            ("static", "Names.KIND", SET, "unknown"),
            // Through a constant, a local and another constant's object.
            ("static", "Names.LAST", SET, "unknown"),
            ("static", "OLD.KIND", SET, "unknown"),
            ("static", "OLD.KIND", OTHER, "MD5?"),
            ("static final", "Names.KIND", SET, "MD5"),
            ("private static", "Names.KIND", SET, "MD5"),
        ] {
            let own = format!("{field} String KIND = \"MD5\";");
            let members = format!("String kind() {{ String kind = {returned}; return kind; }}");
            let rest = format!("class Names {{ {own} static final String LAST = Names.KIND; }}");
            let given = suite(DOCKS, TWO, &format!("{own}\n{members}")) + &rest;
            let seal = seal("", &format!("{}\n{by_call}", ANY.replace("text", "kind")));
            let files = [("Seal.java", &*seal), ("Suite.java", &*given)];
            assert_eq!(read(&files), expected, "{field} {returned} {by_call}");
        }
    }

    /// An enum that holds a constant of another enum, [`MODE`], and has `own`
    /// beside it.
    fn of_mode(header: &str, own: &str) -> String {
        format!(
            "enum Suite {header} {{ OLD(Mode.A), NEW(Mode.B); final Mode mode;\n\
             Suite(Mode mode) {{ this.mode = mode; }}\n\
             String text() {{ return mode.text; }} {own} }}\n"
        )
    }

    const MODE: &str = "enum Mode { A(\"MD5\"), B(\"SHA-1\"); final String text;\n\
                        Mode(String text) { this.text = text; } }\n";

    #[test]
    fn an_enum_that_implements_an_interface_reads_the_same_in_another_file() {
        let any = "void a(Suite s) { hash(s.text()); }";
        let named = [("Named.java", "interface Named { }")];
        let rest =
            "class Rest { static final String DASH = \"-256\"; static String KIND = \"MD5\"; }\n";
        let set = "static void set() { Rest.KIND = \"SHA-1\"; }";
        let dashed = "static final String DASH = \"-256\";";
        for header in ["", "implements Named", "implements java.io.Serializable"] {
            let alone = |constants, members| alone(header, constants, "return text;", members);
            for (given, expected) in [
                (of_mode(header, "") + MODE, "MD5 SHA-1"),
                (of_mode(header, MODE), "MD5 SHA-1"),
                (alone("ONLY(Mode.B.text)", "") + MODE, "SHA-1"),
                (alone("ONLY(\"SHA\" + Suite.DASH)", dashed), "SHA-256"),
                (alone("ONLY(\"SHA\" + Rest.DASH)", "") + rest, "SHA-256"),
                (alone("ONLY(Rest.KIND)", set) + rest, "MD5? SHA-1?"),
            ] {
                let read = near_and_far(&given, any, &named);
                assert_eq!(read, [expected; 2], "{given}");
            }
            // By its name alone, from the class around the enum.
            let dock = |given: &str| format!("class Dock {header} {{ {dashed}\n{given} }}");
            let given = dock(&alone("ONLY(\"SHA\" + DASH)", ""));
            let any = any.replace("Suite", "Dock.Suite");
            let read = near_and_far(&given, &any, &named);
            assert_eq!(read, ["SHA-256"; 2], "{given}");
        }
    }

    #[test]
    fn what_an_enum_inherits_from_another_file_hides_what_its_own_declares() {
        let any = "void a(Suite s) { hash(s.text()); }";
        let header = "implements Named";
        let beside = of_mode(header, "") + MODE;
        let within = of_mode(header, MODE);
        let joined = alone(header, "ONLY(\"SHA\" + Rest.DASH)", "return text;", "")
            + "class Rest { static final String DASH = \"-256\"; }\n";
        for (given, members, expected) in [
            (&beside, "enum Mode { A, B }", "unknown"),
            (&beside, "Quay Mode = new Quay();", "unknown"),
            (&beside, "int A = 1; enum Kind { A, B }", "MD5 SHA-1"),
            // A type that the enum declares goes before an inherited one, but
            // a field before a dot goes before any type.
            (&within, "enum Mode { A, B }", "MD5 SHA-1"),
            (&within, "Quay Mode = new Quay();", "unknown"),
            (
                &joined,
                "class Rest { static final String DASH = \"-512\"; }",
                "unknown",
            ),
            (&joined, "Quay Rest = new Quay();", "unknown"),
            (&joined, "String DASH = \"-512\";", "SHA-256"),
        ] {
            let named = format!("interface Named {{ {members} }}");
            let read = near_and_far(given, any, &[("Named.java", &named)]);
            assert_eq!(read, [expected; 2], "{members} {given}");
        }
        // A constant of the class around the enum, by its name alone.
        let around = format!(
            "class Dock {{ static final String DASH = \"-256\";\n{} }}",
            alone(header, "ONLY(\"SHA\" + DASH)", "return text;", "")
        );
        for (text, expected) in [
            ("-256", "SHA-256"),
            ("-256 ", "unknown"),
            ("-512", "unknown"),
        ] {
            let named = format!("interface Named {{ String DASH = \"{text}\"; }}");
            let any = any.replace("Suite", "Dock.Suite");
            let read = near_and_far(&around, &any, &[("Named.java", &named)]);
            assert_eq!(read, [expected; 2], "{text}");
        }
        // What a name beside it means does not count for a text.
        let twice = alone(
            header,
            "ONLY(\"x\")",
            "return this == null ? LAST : this == ONLY ? LAST : \"SHA-256\";",
            "static final String LAST = Rest.LAST;",
        ) + "class Rest { static final String LAST = \"SHA-512\"; }\n";
        // A class that the class around its own inherits can hide the one that
        // it extends.
        let base = alone("", "ONLY(\"SHA\" + Dock.Rest.DASH)", "return text;", "")
            + "class Base { static final String DASH = \"-256\"; }\n\
               class Dock implements Named { static class Rest extends Base { } }\n";
        // One made by its name, in the code of the enum.
        let made = alone(
            header,
            "ONLY(\"x\")",
            "return Last.KIND;",
            "static void set() { new Rest(\"SHA-1\"); }",
        ) + "class Last { static String KIND = \"MD5\"; }\n\
             class Rest { Rest(String kind) { Last.KIND = kind; } }\n";
        for (given, members, expected) in [
            (&twice, "", "SHA-512 SHA-256"),
            (&twice, "class Rest { }", "SHA-256?"),
            (&base, "", "SHA-256"),
            (&base, "class Base { }", "SHA-256"),
            (
                &base,
                "class Base { static final String DASH = \"-512\"; }",
                "unknown",
            ),
            (&made, "class Rest { Rest(String kind) { } }", "MD5?"),
        ] {
            let named = format!("interface Named {{ {members} }}");
            let read = near_and_far(given, any, &[("Named.java", &named)]);
            assert_eq!(read, [expected; 2], "{members} {given}");
        }
        // The type of a field, which no field hides.
        let typed = alone(
            header,
            "ONLY(\"x\")",
            "Mode mode = pick(); return mode.text;",
            "static native Mode pick();",
        ) + MODE;
        for (members, expected) in [
            ("", "MD5 SHA-1"),
            ("Quay Mode = new Quay();", "MD5 SHA-1"),
            ("enum Mode { A, B }", "unknown"),
        ] {
            let named = format!("interface Named {{ {members} }}");
            let read = near_and_far(&typed, any, &[("Named.java", &named)]);
            assert_eq!(read, [expected; 2], "{members}");
        }
    }

    #[test]
    fn a_name_beside_one_that_cannot_be_told_is_still_read() {
        let set = "static void set() { Rest.KIND = \"SHA-1\"; }";
        let rest = "class Rest { static String KIND = \"MD5\";\n\
                    static final String LAST = \"SHA-512\"; }";
        let given = |returns: &str| {
            let members = "static native String key();\n\
                           static final String LAST = Rest.LAST;\n\
                           static final Map<String, String> NAMES = Map.of(\"a\", LAST);";
            let suite = alone("", "ONLY(\"SHA-256\")", returns, members);
            format!("package org.harborline.docks;\nimport java.util.*;\n{suite}{rest}")
        };
        let own = "package org.harborline.docks;\nclass Map { }";
        for (returns, by_call, by_map, neither) in [
            (
                "return this == null ? text : Rest.KIND;",
                "SHA-256?",
                "SHA-256? MD5?",
                "SHA-256? MD5?",
            ),
            (
                "return this == null ? NAMES.get(key()) : text;",
                "SHA-512 SHA-256",
                "SHA-256?",
                "SHA-512 SHA-256",
            ),
            // One that is also read in another way.
            (
                "return this == null ? NAMES.get(key()) : LAST;",
                "SHA-512",
                "SHA-512?",
                "SHA-512",
            ),
            (
                "return this == null ? NAMES.get(key()) : \"SHA-512\";",
                "SHA-512",
                "SHA-512?",
                "SHA-512",
            ),
            (
                "return this == null ? NAMES.get(key()) : Rest.KIND;",
                "SHA-512?",
                "MD5?",
                "SHA-512? MD5?",
            ),
        ] {
            let given = given(returns);
            let plain = seal("", ANY);
            let sets = seal("", &format!("{ANY}\n{set}"));
            for (seal, others, expected) in [
                (&sets, &[][..], by_call),
                (&plain, &[("Map.java", own)][..], by_map),
                (&plain, &[][..], neither),
            ] {
                let files = [("Seal.java", &**seal), ("Suite.java", &*given)];
                assert_eq!(read(&[&files, others].concat()), expected, "{returns}");
            }
        }
    }

    #[test]
    fn a_name_that_rests_on_too_much_is_left_out() {
        // Each `M` can hold a constant through any of 20 names of `Rest`.
        let given = |fields: usize| {
            let names = |field: usize| (0..20).map(move |name| format!("N{field}_{name}"));
            let held = |field: usize| {
                let picked = names(field).map(|name| format!("b() ? Rest.{name} : "));
                let picked: String = picked.collect();
                format!("static final Mode M{field} = {picked} null;\n")
            };
            let held: String = (0..fields).map(held).collect();
            let read = (0..fields).map(|field| format!("b() ? M{field}.text : "));
            let read: String = read.collect();
            let declared = (0..fields).flat_map(names);
            let declared = declared.map(|name| format!("static final Mode {name} = Mode.A;\n"));
            let declared: String = declared.collect();
            alone(
                "implements Named",
                "ONLY(\"SHA-256\")",
                &format!("return {read} text;"),
                &held,
            ) + &format!("class Rest {{ {declared} }}\n{MODE}")
        };
        let any = "void a(Suite s) { hash(s.text()); }";
        for (fields, far) in [(1, "MD5 SHA-256"), (2, "MD5 SHA-256"), (4, "unknown")] {
            let read = near_and_far(&given(fields), any, &[]);
            assert_eq!(read, ["MD5 SHA-256", far], "{fields}");
        }
    }

    #[test]
    fn a_call_keeps_the_names_it_has_without_an_enum_of_another_file() {
        let own = r#"enum Own { A("MD2"), B("MD5"), C("SHA-1"), D("SHA-224");
                     final String text; Own(String text) { this.text = text; } }"#;
        let given = suite(
            DOCKS,
            r#"A("SHA-256"), B("SHA-384"), C("SHA-512"), D("SHA3-256"), E("SHA3-512")"#,
            "",
        );
        let call = "void a(Own o, Suite s, boolean b) {\n\
                    MessageDigest.getInstance(b ? o.text : s.text()); }";
        let seal = seal("", &format!("{own}\n{call}"));
        let files = [("Seal.java", &*seal), ("Suite.java", &*given)];
        assert_eq!(read(&files), "MD2? MD5? SHA-1? SHA-224?");
    }

    #[test]
    fn an_enum_of_a_file_that_is_not_scanned_reads_the_same() {
        let eight = r#"A("MD2"), B("MD5"), C("SHA-1"), D("SHA-224"), E("SHA-256"), F("SHA-384"), G("SHA-512"), H("MD2")"#;
        let branches = r#"if (this == A) return "MD5";"#.repeat(9);
        // All constants are read together here, by what calls pass.
        let given = alone("", eight, &format!("{branches} return text;"), "");
        let given = format!("package org.harborline.docks;\n{given}");
        let seal = seal("", ANY);
        let analyzer = Analyzer::new().unwrap();
        let class_files = ClassFiles::default();
        let path = Path::new("Seal.java");
        let first = analyzer.scan(path, seal.as_bytes(), &class_files).unwrap();
        let read = || Ok(given.clone().into_bytes());
        let left_out = analyzer.declarations(Path::new("Suite.java"), &first.sought, read);
        let mut index = DeclarationIndex::default();
        index.add([first.declarations, left_out.unwrap()]);
        let scan = analyzer.rescan(path, seal.as_bytes(), &class_files, &index);
        let findings = scan.unwrap().findings;
        let names: Vec<String> = findings.iter().map(Finding::variant_name).collect();
        assert_eq!(
            names,
            [
                "MD5", "MD2", "SHA-1", "SHA-224", "SHA-256", "SHA-384", "SHA-512"
            ]
        );
    }

    #[test]
    fn a_large_enum_is_read_quickly() {
        use std::time::{Duration, Instant};

        let constants: Vec<String> = (0..3000).map(|at| format!("K{at}(\"A{at}\")")).collect();
        let branches: Vec<String> = (0..30)
            .map(|at| format!("if (this == K{at}) return \"B{at}\";"))
            .collect();
        let branches = branches.concat();
        let methods: Vec<String> = (0..300)
            .map(|at| format!("String m{at}() {{ {branches} return text; }}\n"))
            .collect();
        let given = suite(DOCKS, &constants.join(", "), &methods.concat());
        let seal = seal("", "void a(Suite s) { MessageDigest.getInstance(s.m0()); }");
        let start = Instant::now();
        let scan = scan_first(&[("Seal.java", &seal), ("Suite.java", &given)]);
        assert_eq!(scan.findings.len(), 1);
        // Without a limit on the work it takes minutes in a debug build.
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
