-- Synthetic PostgreSQL contract. Apply only to a disposable empty database.
BEGIN;
CREATE SCHEMA family;
REVOKE ALL ON SCHEMA family FROM PUBLIC;
CREATE TABLE family.households(id uuid PRIMARY KEY);
CREATE TABLE family.profiles(
 household_id uuid NOT NULL REFERENCES family.households(id),
 id uuid NOT NULL, PRIMARY KEY(household_id,id)
);
CREATE TABLE family.memberships(
 household_id uuid NOT NULL REFERENCES family.households(id),
 login name NOT NULL, PRIMARY KEY(household_id,login)
);
CREATE TABLE family.grants(
 household_id uuid NOT NULL, login name NOT NULL,
 scope_id uuid NOT NULL,
 class text NOT NULL CHECK(class IN ('schedule','task','note')),
 action text NOT NULL CHECK(action IN ('read','write')),
 starts_at timestamptz NOT NULL, expires_at timestamptz NOT NULL,
 revoked boolean NOT NULL DEFAULT false,
 PRIMARY KEY(household_id,login,scope_id,class,action),
 FOREIGN KEY(household_id,login) REFERENCES family.memberships(household_id,login),
 CHECK(starts_at < expires_at)
);
-- Zero UUID denotes household-only permission, not a wildcard.
ALTER TABLE family.profiles ADD CHECK(id <> '00000000-0000-0000-0000-000000000000');
CREATE TABLE family.records(
 household_id uuid NOT NULL REFERENCES family.households(id),
 id uuid NOT NULL,
 kind text NOT NULL CHECK(kind IN ('appointment','event','task','note','reminder')),
 class text GENERATED ALWAYS AS (CASE WHEN kind='task' THEN 'task' WHEN kind='note' THEN 'note' ELSE 'schedule' END) STORED,
 scope_kind text NOT NULL CHECK(scope_kind IN ('household','child')),
 title text NOT NULL CHECK(octet_length(title) BETWEEN 1 AND 240 AND btrim(title) <> '' AND title !~ '[[:cntrl:]]'),
 due_at timestamptz,
 revision bigint NOT NULL DEFAULT 1 CHECK(revision>0),
 PRIMARY KEY(household_id,id),
 UNIQUE(household_id,id,scope_kind)
);
CREATE TABLE family.record_children(
 household_id uuid NOT NULL, record_id uuid NOT NULL, profile_id uuid NOT NULL,
 scope_kind text NOT NULL DEFAULT 'child' CHECK(scope_kind='child'),
 PRIMARY KEY(household_id,record_id,profile_id),
 FOREIGN KEY(household_id,record_id,scope_kind) REFERENCES family.records(household_id,id,scope_kind),
 FOREIGN KEY(household_id,profile_id) REFERENCES family.profiles(household_id,id)
);
CREATE TABLE family.links(
 household_id uuid NOT NULL, a uuid NOT NULL, b uuid NOT NULL,
 PRIMARY KEY(household_id,a,b), CHECK(a<b),
 FOREIGN KEY(household_id,a) REFERENCES family.records(household_id,id),
 FOREIGN KEY(household_id,b) REFERENCES family.records(household_id,id)
);
-- Fixture login is a real database session_user, not a client-controlled setting.
-- SECURITY DEFINER reads protected tables; caller cannot supply a different principal.
CREATE FUNCTION family.can_access(h uuid,r uuid,requested_action text)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
 SELECT EXISTS (
  SELECT 1 FROM family.records rec
  WHERE rec.household_id=h AND rec.id=r
    AND requested_action IN ('read','write')
    AND EXISTS (SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user)
    AND (
      (rec.scope_kind='household' AND EXISTS (
        SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user
          AND g.scope_id='00000000-0000-0000-0000-000000000000'
          AND g.class=rec.class AND g.action=requested_action AND NOT g.revoked
          AND g.starts_at<=statement_timestamp() AND statement_timestamp()<g.expires_at
      ))
      OR
      (rec.scope_kind='child' AND EXISTS (
        SELECT 1 FROM family.record_children c WHERE c.household_id=h AND c.record_id=r
      ) AND NOT EXISTS (
        SELECT 1 FROM family.record_children c WHERE c.household_id=h AND c.record_id=r
        AND NOT EXISTS (
          SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user
          AND g.scope_id=c.profile_id AND g.class=rec.class AND g.action=requested_action
          AND NOT g.revoked AND g.starts_at<=statement_timestamp() AND statement_timestamp()<g.expires_at
        )
      ))
    )
 );
$$;
REVOKE ALL ON FUNCTION family.can_access(uuid,uuid,text) FROM PUBLIC;
ALTER TABLE family.records ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.record_children ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.links ENABLE ROW LEVEL SECURITY;
CREATE POLICY visible_records ON family.records FOR SELECT USING (family.can_access(household_id,id,'read'));
CREATE POLICY visible_children ON family.record_children FOR SELECT USING (family.can_access(household_id,record_id,'read'));
CREATE POLICY visible_links ON family.links FOR SELECT USING (
 family.can_access(household_id,a,'read') AND family.can_access(household_id,b,'read')
);
-- Deliberately no direct INSERT/UPDATE/DELETE permission for fixture logins.
-- One atomic compare-and-swap. No distinction between hidden, absent or stale.
CREATE FUNCTION family.update_record(h uuid,r uuid,expected bigint,new_title text,new_due timestamptz)
RETURNS bigint LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
 UPDATE family.records rec
 SET title=new_title,due_at=new_due,revision=rec.revision+1
 WHERE rec.household_id=h AND rec.id=r AND rec.revision=expected
   AND rec.revision<9223372036854775807
   AND family.can_access(h,r,'read') AND family.can_access(h,r,'write')
 RETURNING rec.revision;
$$;
REVOKE ALL ON FUNCTION family.update_record(uuid,uuid,bigint,text,timestamptz) FROM PUBLIC;
GRANT USAGE ON SCHEMA family TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
GRANT SELECT ON family.records,family.record_children,family.links TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
GRANT EXECUTE ON FUNCTION family.can_access(uuid,uuid,text),family.update_record(uuid,uuid,bigint,text,timestamptz) TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
COMMIT;
