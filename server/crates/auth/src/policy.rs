//! The policy module (SRV-036): one table that says what each role may do, and the scopes that
//! carry those limits into queries.
//!
//! The matrix comes from `docs/01-user-roles-and-personas.md` and
//! `experience/05-roles-and-server-journeys.md` section 2.2. Those numbers marked "assumption"
//! there are still assumptions here.
//!
//! A scope can only be made here, from a [`Principal`]. So code that needs one has to have passed
//! a policy check, and has no way to name another profile's data.

use crate::AuthError;

/// Roles R1 to R8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// R1. One per server.
    Owner,
    /// R2. Delegated by the owner.
    Admin,
    /// R3. Metadata, artwork and collections.
    Curator,
    /// R4. Someone in the home.
    Member,
    /// R5. A remote friend.
    Guest,
    /// R6. A child, within a rating ceiling.
    Child,
    /// R7. A TV or kiosk that plays with nobody signed in.
    Device,
    /// R8. A tool using a scoped token.
    Automation,
}

impl Role {
    /// Every role, in order.
    pub const ALL: [Role; 8] = [
        Role::Owner,
        Role::Admin,
        Role::Curator,
        Role::Member,
        Role::Guest,
        Role::Child,
        Role::Device,
        Role::Automation,
    ];

    /// The stored and API form.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Admin => "admin",
            Role::Curator => "curator",
            Role::Member => "member",
            Role::Guest => "guest",
            Role::Child => "child",
            Role::Device => "device",
            Role::Automation => "automation",
        }
    }

    /// Reads the stored form.
    pub fn parse(text: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.as_str() == text)
    }

    /// Whether this role signs in with a password. Children, devices and tools don't: a child uses
    /// a device a parent paired, and R8 gets scoped tokens from SRV-221.
    pub fn uses_password(self) -> bool {
        matches!(
            self,
            Role::Owner | Role::Admin | Role::Curator | Role::Member | Role::Guest
        )
    }

    /// Whether the role's new profiles reach every library unless told otherwise.
    pub fn default_all_libraries(self) -> bool {
        matches!(
            self,
            Role::Owner | Role::Admin | Role::Curator | Role::Member
        )
    }

    /// The default limits, from `experience/05` section 2.2. `None` means no limit.
    pub fn default_limits(self) -> Limits {
        let (max_streams, can_download, is_remote_allowed, max_bitrate_kbps) = match self {
            Role::Owner | Role::Admin | Role::Curator => (None, true, true, None),
            Role::Member => (Some(2), true, true, None),
            Role::Guest => (Some(1), false, true, Some(8_000)),
            Role::Child => (Some(1), false, false, None),
            Role::Device => (Some(1), false, false, None),
            Role::Automation => (Some(0), false, true, None),
        };
        Limits {
            max_streams,
            can_download,
            is_remote_allowed,
            max_bitrate_kbps,
            rating_ceiling_age: None,
        }
    }
}

/// Per-profile limits. Stored overrides replace these. Playback, which enforces most of them,
/// isn't built yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Limits {
    pub max_streams: Option<i64>,
    pub can_download: bool,
    pub is_remote_allowed: bool,
    pub max_bitrate_kbps: Option<i64>,
    pub rating_ceiling_age: Option<i64>,
}

/// Everything the server checks permission for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    /// Change server identity or ownership.
    ManageOwnership,
    /// Create, change and disable users.
    ManageUsers,
    /// Read and change server settings.
    ManageServer,
    /// Create libraries, scan them, and see file paths.
    ManageLibraries,
    /// Read background jobs.
    ViewJobs,
    /// Read the audit log.
    ViewAudit,
    /// See and revoke anyone's devices.
    ManageDevices,
    /// See and stop other people's playback sessions (SRV-286), for accounts the caller may manage.
    ManagePlayback,
    /// Approve a device-code request, for a profile the caller may bind.
    ApproveDevices,
    /// Edit metadata, artwork and collections.
    EditMetadata,
    /// List libraries, limited by [`LibraryScope`].
    BrowseLibraries,
    /// Push and pull watch state for the caller's own profile.
    SyncOwnProfile,
    /// See this device and sign out.
    UseOwnSession,
    /// See and revoke this account's own devices.
    ManageOwnDevices,
    /// Change this account's own password.
    ChangeOwnPassword,
    /// Add, list and remove this account's own passkeys (SRV-031).
    ManageOwnPasskeys,
    /// Add profiles to this account, including child profiles.
    ManageOwnProfiles,
    /// Start a scan of a library, and nothing else about libraries (SRV-221). Kept apart from
    /// [`Permission::ManageLibraries`] so a scoped token can scan without being able to change or delete.
    ScanLibraries,
    /// See other people's playback sessions, for accounts the caller may manage, without stopping them
    /// (SRV-221). [`Permission::ManagePlayback`] sees and stops.
    ViewPlayback,
    /// Create scoped tokens for this account (SRV-221).
    ManageScopedTokens,
}

impl Permission {
    /// Every permission.
    pub const ALL: [Permission; 20] = [
        Permission::ManageOwnership,
        Permission::ManageUsers,
        Permission::ManageServer,
        Permission::ManageLibraries,
        Permission::ViewJobs,
        Permission::ViewAudit,
        Permission::ManageDevices,
        Permission::ManagePlayback,
        Permission::ApproveDevices,
        Permission::EditMetadata,
        Permission::BrowseLibraries,
        Permission::SyncOwnProfile,
        Permission::UseOwnSession,
        Permission::ManageOwnDevices,
        Permission::ChangeOwnPassword,
        Permission::ManageOwnPasskeys,
        Permission::ManageOwnProfiles,
        Permission::ScanLibraries,
        Permission::ViewPlayback,
        Permission::ManageScopedTokens,
    ];

    /// The stored and API form.
    pub fn as_str(self) -> &'static str {
        match self {
            Permission::ManageOwnership => "manage_ownership",
            Permission::ManageUsers => "manage_users",
            Permission::ManageServer => "manage_server",
            Permission::ManageLibraries => "manage_libraries",
            Permission::ViewJobs => "view_jobs",
            Permission::ViewAudit => "view_audit",
            Permission::ManageDevices => "manage_devices",
            Permission::ManagePlayback => "manage_playback",
            Permission::ApproveDevices => "approve_devices",
            Permission::EditMetadata => "edit_metadata",
            Permission::BrowseLibraries => "browse_libraries",
            Permission::SyncOwnProfile => "sync_own_profile",
            Permission::UseOwnSession => "use_own_session",
            Permission::ManageOwnDevices => "manage_own_devices",
            Permission::ChangeOwnPassword => "change_own_password",
            Permission::ManageOwnPasskeys => "manage_own_passkeys",
            Permission::ManageOwnProfiles => "manage_own_profiles",
            Permission::ScanLibraries => "scan_libraries",
            Permission::ViewPlayback => "view_playback",
            Permission::ManageScopedTokens => "manage_scoped_tokens",
        }
    }
}

/// The matrix. An unlisted pair is a refusal.
pub fn role_allows(role: Role, permission: Permission) -> bool {
    use Permission as P;
    use Role as R;
    match permission {
        P::ManageOwnership => role == R::Owner,
        P::ManageUsers
        | P::ManageServer
        | P::ManageLibraries
        | P::ViewJobs
        | P::ViewAudit
        | P::ManageDevices
        | P::ManagePlayback
        | P::ScanLibraries
        | P::ViewPlayback
        | P::ManageScopedTokens => matches!(role, R::Owner | R::Admin),
        // R4 is a proposal in experience/05 section 2.2, and [`Principal::may_bind`] holds them
        // to their own profiles.
        P::ApproveDevices => matches!(role, R::Owner | R::Admin | R::Member),
        P::EditMetadata => matches!(role, R::Owner | R::Admin | R::Curator),
        P::BrowseLibraries | P::SyncOwnProfile => !matches!(role, R::Automation),
        P::UseOwnSession => true,
        P::ManageOwnDevices | P::ChangeOwnPassword | P::ManageOwnPasskeys => matches!(
            role,
            R::Owner | R::Admin | R::Curator | R::Member | R::Guest
        ),
        P::ManageOwnProfiles => matches!(role, R::Owner | R::Admin | R::Curator | R::Member),
    }
}

/// What a device may do, on top of what its role allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceScope {
    /// A person signed in on this device with a password or passkey.
    Full,
    /// Paired by code, even by an owner. It never gets admin rights (`experience/05` section 2.1,
    /// threat model TOK-6). It can watch and report what it watched.
    Viewing,
    /// R7: a kiosk or kids' room TV with nobody signed in.
    Unattended,
}

impl DeviceScope {
    /// The stored form.
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceScope::Full => "full",
            DeviceScope::Viewing => "viewing",
            DeviceScope::Unattended => "unattended",
        }
    }

    /// Reads the stored form.
    pub fn parse(text: &str) -> Option<DeviceScope> {
        match text {
            "full" => Some(DeviceScope::Full),
            "viewing" => Some(DeviceScope::Viewing),
            "unattended" => Some(DeviceScope::Unattended),
            _ => None,
        }
    }

    fn allows(self, permission: Permission) -> bool {
        match self {
            DeviceScope::Full => true,
            DeviceScope::Viewing | DeviceScope::Unattended => matches!(
                permission,
                Permission::BrowseLibraries
                    | Permission::SyncOwnProfile
                    | Permission::UseOwnSession
            ),
        }
    }
}

/// One thing a scoped token may do (SRV-221). A script, tool or plugin gets a token with a few of
/// these, never a person's own token.
///
/// Each scope grants a short list of permissions ([`TokenScope::grants`]), and the API keeps the list of
/// routes each one opens. A scoped token needs both: the route must be on its scopes' list, and every
/// permission the route checks must be one its scopes grant. On top of that the token acts as its
/// account and profile, looked up on every request, so it never does more than they could.
///
/// Append only: a stored scope must always read back. Plugins (SRV-130) and receivers (SRV-226) will add
/// scopes of their own here; a receiver's will also name the one session it may touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TokenScope {
    /// Read libraries and their items, and search them, within the profile's libraries and ceiling.
    LibraryRead,
    /// Start a library scan and follow its job. For download tools that add files.
    LibraryScan,
    /// See playback sessions, as an admin's overview does. For dashboards.
    PlaybackRead,
}

impl TokenScope {
    /// Every scope, in order.
    pub const ALL: [TokenScope; 3] = [
        TokenScope::LibraryRead,
        TokenScope::LibraryScan,
        TokenScope::PlaybackRead,
    ];

    /// The stored and API form.
    pub fn as_str(self) -> &'static str {
        match self {
            TokenScope::LibraryRead => "library_read",
            TokenScope::LibraryScan => "library_scan",
            TokenScope::PlaybackRead => "playback_read",
        }
    }

    /// Reads the stored form.
    pub fn parse(text: &str) -> Option<TokenScope> {
        TokenScope::ALL.into_iter().find(|s| s.as_str() == text)
    }

    /// The permissions this scope grants. Nothing else: no scope grants anything about accounts,
    /// devices, sign-in, settings or tokens.
    pub fn grants(self) -> &'static [Permission] {
        match self {
            TokenScope::LibraryRead => &[Permission::BrowseLibraries],
            TokenScope::LibraryScan => &[Permission::ScanLibraries, Permission::ViewJobs],
            TokenScope::PlaybackRead => &[Permission::ViewPlayback],
        }
    }
}

/// The scopes of one scoped token: sorted, each once, and never empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenScopes(Vec<TokenScope>);

impl TokenScopes {
    /// The set of these scopes. `None` when there are none, because a token that may do nothing is a
    /// mistake.
    pub fn new(scopes: impl IntoIterator<Item = TokenScope>) -> Option<TokenScopes> {
        let mut scopes: Vec<TokenScope> = scopes.into_iter().collect();
        scopes.sort_unstable();
        scopes.dedup();
        (!scopes.is_empty()).then_some(TokenScopes(scopes))
    }

    /// Reads the stored form: names joined by single spaces. Any name this build doesn't know fails
    /// the whole set, so a stored token never quietly gains or loses a scope.
    pub fn parse(stored: &str) -> Option<TokenScopes> {
        let scopes: Option<Vec<TokenScope>> = stored.split(' ').map(TokenScope::parse).collect();
        TokenScopes::new(scopes?)
    }

    /// The stored form.
    pub fn stored(&self) -> String {
        self.0
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The scopes, in order.
    pub fn iter(&self) -> impl Iterator<Item = TokenScope> + '_ {
        self.0.iter().copied()
    }

    /// Whether one of these scopes is this one.
    pub fn contains(&self, scope: TokenScope) -> bool {
        self.0.contains(&scope)
    }

    /// Whether one of these scopes grants this permission.
    pub fn grant(&self, permission: Permission) -> bool {
        self.0.iter().any(|s| s.grants().contains(&permission))
    }
}

/// Who is making a request, worked out afresh from the database on every request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    /// The account.
    pub user_id: String,
    /// The role on the account.
    pub account_role: Role,
    /// The profile this device is bound to.
    pub profile_id: String,
    /// That profile's number in the sync log.
    pub profile_sync_id: i64,
    /// Whether that profile is a child's.
    pub is_child_profile: bool,
    /// The profile's rating ceiling, as an age.
    pub rating_ceiling_age: Option<i64>,
    /// Whether the profile reaches every library, by grant.
    pub all_libraries: bool,
    /// This device.
    pub device_id: String,
    /// What this device may do.
    pub device_scope: DeviceScope,
    /// When this device last proved the password.
    pub fresh_auth_at_ms: Option<i64>,
    /// Whether the profile has time windows and none holds now (SRV-037). Worked out when the caller
    /// is looked up, on the server's clock, so a window ending mid-film counts from the next request.
    pub outside_time_window: bool,
    /// Set when the caller is a scoped token (SRV-221), not a person's device. Then `device_id` is the
    /// token's ID, and the caller may do only what these scopes grant.
    pub token_scopes: Option<TokenScopes>,
}

impl Principal {
    /// The role that counts here. A child profile acts as R6 whatever its account's role is, and an
    /// unattended device as R7. Neither can reach adult rights without signing in again.
    pub fn effective_role(&self) -> Role {
        if self.is_child_profile {
            Role::Child
        } else if self.device_scope == DeviceScope::Unattended {
            Role::Device
        } else {
            self.account_role
        }
    }

    /// Whether this caller may do this. A scoped token also needs one of its scopes to grant it.
    pub fn allows(&self, permission: Permission) -> bool {
        role_allows(self.effective_role(), permission)
            && self.device_scope.allows(permission)
            && self
                .token_scopes
                .as_ref()
                .is_none_or(|scopes| scopes.grant(permission))
    }

    /// Whether this caller is a scoped token rather than a person's device (SRV-221).
    pub fn is_scoped_token(&self) -> bool {
        self.token_scopes.is_some()
    }

    /// Refuses unless this caller may do this.
    pub fn require(&self, permission: Permission) -> Result<(), AuthError> {
        if self.allows(permission) {
            Ok(())
        } else {
            Err(AuthError::Forbidden)
        }
    }

    /// Refuses unless this device proved the password recently (threat model T-2).
    pub fn require_fresh(&self, now_ms: i64) -> Result<(), AuthError> {
        match self.fresh_auth_at_ms {
            Some(at) if now_ms - at <= crate::service::FRESH_CHECK_LIFE_MS => Ok(()),
            _ => Err(AuthError::FreshCheckRequired),
        }
    }

    /// The caller's own profile, for sync. There is no way to ask for another's.
    pub fn profile_scope(&self) -> Result<ProfileScope, AuthError> {
        self.require(Permission::SyncOwnProfile)?;
        Ok(ProfileScope {
            profile_sync_id: self.profile_sync_id,
            device_id: self.device_id.clone(),
        })
    }

    /// Refuses when the profile is outside its time windows (SRV-037). Every way to content goes through
    /// [`Principal::library_scope`], which checks this, so a profile outside its windows reaches no
    /// library, item, file, search or session. Its own account, sign-in and sync log stay open, and so
    /// does switching profile with a PIN.
    pub fn require_within_time_window(&self) -> Result<(), AuthError> {
        if self.outside_time_window {
            Err(AuthError::OutsideTimeWindow)
        } else {
            Ok(())
        }
    }

    /// Which libraries this caller may list. None at all outside the profile's time windows.
    pub fn library_scope(&self) -> Result<LibraryScope, AuthError> {
        self.require(Permission::BrowseLibraries)?;
        self.require_within_time_window()?;
        Ok(match self.effective_role() {
            Role::Owner | Role::Admin | Role::Curator => LibraryScope::All,
            Role::Automation => LibraryScope::Nothing,
            // A child sees only what was granted by name, and within those only what its ceiling
            // allows ([`Principal::content_scope`]). "All" stays refused for now (SRV-291).
            Role::Child => LibraryScope::Granted(self.profile_id.clone()),
            Role::Member | Role::Guest | Role::Device => {
                if self.all_libraries {
                    LibraryScope::All
                } else {
                    LibraryScope::Granted(self.profile_id.clone())
                }
            }
        })
    }

    /// The oldest age rating this caller may see, if there's a limit (SRV-291). It's the profile's
    /// `rating_ceiling_age`, whatever the role, so an admin's own profile with a ceiling is held to
    /// it too. A child's profile with none, which the server never makes, sees nothing rated at
    /// all (fail closed).
    pub fn rating_ceiling(&self) -> Option<i64> {
        match self.rating_ceiling_age {
            Some(age) => Some(age),
            None if self.is_child_profile => Some(NO_AGE_FITS),
            None => None,
        }
    }

    /// Which files and items this caller may reach: its libraries, and its rating ceiling.
    pub fn content_scope(&self) -> Result<ContentScope, AuthError> {
        Ok(ContentScope {
            libraries: self.library_scope()?,
            max_age: self.rating_ceiling(),
        })
    }

    /// Whether this caller may act on an account with this role. The owner may act on anyone.
    /// An admin may act on anyone below admin, so only the owner makes or changes an admin.
    pub fn may_manage(&self, target: Role) -> bool {
        self.allows(Permission::ManageUsers) && self.outranks(target)
    }

    /// Whether this caller's role is above an account with this role: the owner is above everyone
    /// else, and an admin above anyone below admin. Every "act on another account" rule uses this
    /// beside a permission.
    fn outranks(&self, target: Role) -> bool {
        match self.effective_role() {
            Role::Owner => target != Role::Owner,
            Role::Admin => !matches!(target, Role::Owner | Role::Admin),
            _ => false,
        }
    }

    /// Whether this caller may see, but not stop, a playback session of this account (SRV-221): the
    /// same accounts as [`Principal::may_stop_playback_of`], with [`Permission::ViewPlayback`].
    pub fn may_see_playback_of(&self, target_user_id: &str, target_role: Role) -> bool {
        self.allows(Permission::ViewPlayback)
            && (target_user_id == self.user_id || self.outranks(target_role))
    }

    /// Whether this caller may see and stop a playback session of this account (SRV-286). The same
    /// rule as for that account's devices: the owner may for anyone, an admin for their own account
    /// and anyone below admin. A session of the caller's own profile needs no permission at all, and
    /// is checked where sessions are kept.
    pub fn may_stop_playback_of(&self, target_user_id: &str, target_role: Role) -> bool {
        self.allows(Permission::ManagePlayback)
            && (target_user_id == self.user_id || self.may_manage(target_role))
    }

    /// Whether this caller may bind a paired device to a profile of this account.
    pub fn may_bind(&self, target_user_id: &str, target_role: Role) -> bool {
        self.allows(Permission::ApproveDevices)
            && (target_user_id == self.user_id || self.may_manage(target_role))
    }
}

/// Proof that a caller may touch one profile's sync log, naming that profile and this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileScope {
    profile_sync_id: i64,
    device_id: String,
}

impl ProfileScope {
    /// The profile's number in the sync log.
    pub fn profile_sync_id(&self) -> i64 {
        self.profile_sync_id
    }

    /// The device asking.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }
}

/// Which libraries a caller may reach. The database layer applies it in SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryScope {
    /// All of them.
    All,
    /// Those granted to this profile.
    Granted(String),
    /// None.
    Nothing,
}

impl LibraryScope {
    /// The form the database layer takes.
    pub fn filter(&self) -> mp_db::LibraryFilter<'_> {
        match self {
            LibraryScope::All => mp_db::LibraryFilter::All,
            LibraryScope::Granted(profile) => mp_db::LibraryFilter::GrantedTo(profile),
            LibraryScope::Nothing => mp_db::LibraryFilter::Nothing,
        }
    }
}

/// A ceiling below every rating's age, which ages run from 0 to 21.
const NO_AGE_FITS: i64 = -1;

/// Which files and items a caller may reach. The database layer applies both parts in SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentScope {
    /// Which libraries.
    pub libraries: LibraryScope,
    /// The oldest age rating allowed, if there's a ceiling. See [`Principal::rating_ceiling`].
    pub max_age: Option<i64>,
}

impl ContentScope {
    /// The form the database layer takes.
    pub fn filter(&self) -> mp_db::ContentFilter<'_> {
        mp_db::ContentFilter {
            libraries: self.libraries.filter(),
            max_age: self.max_age,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ceiling_follows_the_profile_and_a_child_without_one_sees_nothing_rated() {
        let mut child = principal(Role::Member, DeviceScope::Viewing, true);
        assert_eq!(child.rating_ceiling(), Some(10));
        child.rating_ceiling_age = None;
        assert_eq!(child.rating_ceiling(), Some(NO_AGE_FITS));
        let mut admin = principal(Role::Admin, DeviceScope::Full, false);
        assert_eq!(admin.rating_ceiling(), None);
        admin.rating_ceiling_age = Some(15);
        assert_eq!(admin.rating_ceiling(), Some(15));
        let scope = admin.content_scope().unwrap();
        assert_eq!(scope.max_age, Some(15));
        assert_eq!(scope.libraries, LibraryScope::All);
        let tool = principal(Role::Automation, DeviceScope::Full, false);
        assert!(tool.content_scope().is_err());
    }

    fn principal(role: Role, scope: DeviceScope, is_child: bool) -> Principal {
        Principal {
            user_id: "usr_a".into(),
            account_role: role,
            profile_id: "prf_a".into(),
            profile_sync_id: 1,
            is_child_profile: is_child,
            rating_ceiling_age: is_child.then_some(10),
            all_libraries: true,
            device_id: "dev_a".into(),
            device_scope: scope,
            fresh_auth_at_ms: None,
            outside_time_window: false,
            token_scopes: None,
        }
    }

    #[test]
    fn outside_its_time_window_a_profile_reaches_no_content_but_keeps_its_own_sync() {
        let mut child = principal(Role::Member, DeviceScope::Viewing, true);
        assert!(child.content_scope().is_ok());
        child.outside_time_window = true;
        assert!(matches!(
            child.library_scope(),
            Err(AuthError::OutsideTimeWindow)
        ));
        assert!(matches!(
            child.content_scope(),
            Err(AuthError::OutsideTimeWindow)
        ));
        assert!(child.profile_scope().is_ok());
    }

    /// The matrix, written out by hand as a second copy, so an accidental edit to `role_allows`
    /// fails here. Rows are permissions, columns are R1 to R8.
    #[test]
    fn permission_matrix() {
        use Permission as P;
        let table: &[(Permission, [u8; 8])] = &[
            (P::ManageOwnership, [1, 0, 0, 0, 0, 0, 0, 0]),
            (P::ManageUsers, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ManageServer, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ManageLibraries, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ViewJobs, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ViewAudit, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ManageDevices, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ManagePlayback, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ApproveDevices, [1, 1, 0, 1, 0, 0, 0, 0]),
            (P::EditMetadata, [1, 1, 1, 0, 0, 0, 0, 0]),
            (P::BrowseLibraries, [1, 1, 1, 1, 1, 1, 1, 0]),
            (P::SyncOwnProfile, [1, 1, 1, 1, 1, 1, 1, 0]),
            (P::UseOwnSession, [1, 1, 1, 1, 1, 1, 1, 1]),
            (P::ManageOwnDevices, [1, 1, 1, 1, 1, 0, 0, 0]),
            (P::ChangeOwnPassword, [1, 1, 1, 1, 1, 0, 0, 0]),
            (P::ManageOwnPasskeys, [1, 1, 1, 1, 1, 0, 0, 0]),
            (P::ManageOwnProfiles, [1, 1, 1, 1, 0, 0, 0, 0]),
            (P::ScanLibraries, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ViewPlayback, [1, 1, 0, 0, 0, 0, 0, 0]),
            (P::ManageScopedTokens, [1, 1, 0, 0, 0, 0, 0, 0]),
        ];
        assert_eq!(
            table.len(),
            Permission::ALL.len(),
            "every permission listed"
        );
        for (permission, row) in table {
            for (role, allowed) in Role::ALL.iter().zip(row) {
                assert_eq!(
                    role_allows(*role, *permission),
                    *allowed == 1,
                    "{role:?} {permission:?}"
                );
            }
        }
    }

    #[test]
    fn roles_round_trip_through_text() {
        for role in Role::ALL {
            assert_eq!(Role::parse(role.as_str()), Some(role));
        }
        assert_eq!(Role::parse("root"), None);
    }

    #[test]
    fn a_paired_device_has_no_admin_rights_even_for_an_owner() {
        let tv = principal(Role::Owner, DeviceScope::Viewing, false);
        for permission in Permission::ALL {
            let allowed = matches!(
                permission,
                Permission::BrowseLibraries
                    | Permission::SyncOwnProfile
                    | Permission::UseOwnSession
            );
            assert_eq!(tv.allows(permission), allowed, "{permission:?}");
        }
    }

    #[test]
    fn a_child_profile_acts_as_a_child_whatever_the_account_is() {
        let child = principal(Role::Owner, DeviceScope::Full, true);
        assert_eq!(child.effective_role(), Role::Child);
        assert!(!child.allows(Permission::ManageUsers));
        assert!(!child.allows(Permission::ChangeOwnPassword));
        assert!(child.allows(Permission::SyncOwnProfile));
        assert_eq!(
            child.library_scope().unwrap(),
            LibraryScope::Granted("prf_a".into()),
            "a child never gets every library, even if the flag says so"
        );
    }

    #[test]
    fn an_unattended_device_acts_as_r7() {
        let kiosk = principal(Role::Member, DeviceScope::Unattended, false);
        assert_eq!(kiosk.effective_role(), Role::Device);
        assert!(!kiosk.allows(Permission::ApproveDevices));
    }

    #[test]
    fn only_the_owner_manages_admins_and_nobody_manages_the_owner() {
        let owner = principal(Role::Owner, DeviceScope::Full, false);
        let admin = principal(Role::Admin, DeviceScope::Full, false);
        let member = principal(Role::Member, DeviceScope::Full, false);
        assert!(owner.may_manage(Role::Admin));
        assert!(!owner.may_manage(Role::Owner));
        assert!(!admin.may_manage(Role::Admin));
        assert!(!admin.may_manage(Role::Owner));
        assert!(admin.may_manage(Role::Member));
        for role in Role::ALL {
            assert!(!member.may_manage(role), "{role:?}");
        }
    }

    #[test]
    fn only_owners_and_admins_stop_other_peoples_playback_and_not_from_a_paired_device() {
        let owner = principal(Role::Owner, DeviceScope::Full, false);
        let admin = principal(Role::Admin, DeviceScope::Full, false);
        assert!(owner.may_stop_playback_of("usr_b", Role::Admin));
        assert!(owner.may_stop_playback_of("usr_b", Role::Child));
        assert!(
            owner.may_stop_playback_of("usr_a", Role::Owner),
            "another profile of their own"
        );
        assert!(admin.may_stop_playback_of("usr_b", Role::Member));
        assert!(admin.may_stop_playback_of("usr_b", Role::Guest));
        assert!(
            admin.may_stop_playback_of("usr_a", Role::Admin),
            "their own account"
        );
        assert!(!admin.may_stop_playback_of("usr_b", Role::Admin));
        assert!(!admin.may_stop_playback_of("usr_b", Role::Owner));
        for role in [Role::Curator, Role::Member, Role::Guest] {
            let someone = principal(role, DeviceScope::Full, false);
            for target in Role::ALL {
                assert!(
                    !someone.may_stop_playback_of("usr_b", target),
                    "{role:?} {target:?}"
                );
            }
        }
        let tv = principal(Role::Owner, DeviceScope::Viewing, false);
        assert!(!tv.may_stop_playback_of("usr_b", Role::Member));
        let child = principal(Role::Owner, DeviceScope::Full, true);
        assert!(!child.may_stop_playback_of("usr_b", Role::Member));
    }

    #[test]
    fn a_member_binds_devices_only_to_their_own_account() {
        let member = principal(Role::Member, DeviceScope::Full, false);
        assert!(member.may_bind("usr_a", Role::Member));
        assert!(!member.may_bind("usr_b", Role::Member));
        let admin = principal(Role::Admin, DeviceScope::Full, false);
        assert!(admin.may_bind("usr_b", Role::Member));
        assert!(!admin.may_bind("usr_b", Role::Owner));
    }

    #[test]
    fn a_stale_or_missing_password_check_is_refused() {
        let mut p = principal(Role::Owner, DeviceScope::Full, false);
        assert!(p.require_fresh(1_000).is_err());
        p.fresh_auth_at_ms = Some(1_000);
        assert!(p.require_fresh(1_001).is_ok());
        assert!(
            p.require_fresh(1_000 + crate::service::FRESH_CHECK_LIFE_MS + 1)
                .is_err()
        );
    }

    #[test]
    fn automation_reaches_no_library_and_no_sync() {
        let tool = principal(Role::Automation, DeviceScope::Full, false);
        assert!(tool.profile_scope().is_err());
        assert!(tool.library_scope().is_err());
    }

    fn scoped(role: Role, is_child: bool, scopes: &[TokenScope]) -> Principal {
        Principal {
            token_scopes: TokenScopes::new(scopes.iter().copied()),
            ..principal(role, DeviceScope::Full, is_child)
        }
    }

    /// SRV-221: a scoped token gets exactly what its scopes grant and its account's role allows, and
    /// nothing about accounts, devices, sign-in, settings or tokens, even from the owner.
    #[test]
    fn a_scoped_token_has_only_what_its_scopes_grant_and_its_role_allows() {
        let all = scoped(Role::Owner, false, &TokenScope::ALL);
        let granted: Vec<Permission> = TokenScope::ALL
            .iter()
            .flat_map(|s| s.grants().iter().copied())
            .collect();
        for permission in Permission::ALL {
            assert_eq!(
                all.allows(permission),
                granted.contains(&permission),
                "{permission:?}"
            );
        }
        for never in [
            Permission::ManageOwnership,
            Permission::ManageUsers,
            Permission::ManageServer,
            Permission::ManageLibraries,
            Permission::ManageDevices,
            Permission::ManagePlayback,
            Permission::ApproveDevices,
            Permission::UseOwnSession,
            Permission::ManageOwnDevices,
            Permission::ChangeOwnPassword,
            Permission::ManageOwnProfiles,
            Permission::ManageScopedTokens,
            Permission::SyncOwnProfile,
        ] {
            assert!(!granted.contains(&never), "no scope grants {never:?}");
        }
        assert!(all.profile_scope().is_err(), "no sync");
        let read = scoped(Role::Owner, false, &[TokenScope::LibraryRead]);
        assert!(read.allows(Permission::BrowseLibraries));
        assert!(!read.allows(Permission::ScanLibraries));
        assert!(!read.allows(Permission::ViewPlayback));
        // Never more than the account: a member's token can't scan or see others' playback.
        let member = scoped(Role::Member, false, &TokenScope::ALL);
        assert!(member.allows(Permission::BrowseLibraries));
        assert!(!member.allows(Permission::ScanLibraries));
        assert!(!member.allows(Permission::ViewPlayback));
        assert!(!member.may_see_playback_of("usr_b", Role::Guest));
        // On a child's profile it acts as the child, ceiling and libraries included.
        let child = scoped(Role::Owner, true, &TokenScope::ALL);
        assert_eq!(child.effective_role(), Role::Child);
        assert!(!child.allows(Permission::ScanLibraries));
        assert_eq!(child.content_scope().unwrap().max_age, Some(10));
        assert_eq!(
            child.library_scope().unwrap(),
            LibraryScope::Granted("prf_a".into())
        );
        let mut late = child.clone();
        late.outside_time_window = true;
        assert!(late.library_scope().is_err());
        // A playback reader sees the same accounts an admin may stop, and stops none.
        let watcher = scoped(Role::Admin, false, &[TokenScope::PlaybackRead]);
        assert!(watcher.may_see_playback_of("usr_b", Role::Member));
        assert!(watcher.may_see_playback_of("usr_a", Role::Admin));
        assert!(!watcher.may_see_playback_of("usr_b", Role::Admin));
        assert!(!watcher.may_stop_playback_of("usr_b", Role::Member));
        assert!(!watcher.may_manage(Role::Member));
    }

    #[test]
    fn scopes_round_trip_and_an_unknown_one_spoils_the_set() {
        for scope in TokenScope::ALL {
            assert_eq!(TokenScope::parse(scope.as_str()), Some(scope));
        }
        let set = TokenScopes::new([
            TokenScope::PlaybackRead,
            TokenScope::LibraryRead,
            TokenScope::PlaybackRead,
        ])
        .unwrap();
        assert_eq!(set.stored(), "library_read playback_read");
        assert_eq!(TokenScopes::parse(&set.stored()), Some(set));
        assert_eq!(TokenScopes::parse("library_read root"), None);
        assert_eq!(TokenScopes::parse(""), None);
        assert_eq!(TokenScopes::new([]), None);
    }

    #[test]
    fn default_limits_follow_the_plan() {
        assert_eq!(Role::Owner.default_limits().max_streams, None);
        assert_eq!(Role::Member.default_limits().max_streams, Some(2));
        let guest = Role::Guest.default_limits();
        assert_eq!(guest.max_streams, Some(1));
        assert!(!guest.can_download);
        assert_eq!(guest.max_bitrate_kbps, Some(8_000));
        assert!(!Role::Child.default_limits().is_remote_allowed);
    }
}
