//! The old GoldSrc server calls ISteamGameServer::SendUserConnectAndAuthenticate.
//! Its matching Steamworks entry point is ISteamUser::InitiateGameConnection.
//! Only a playing client needs the local Steam runtime.
use anyhow::{Context, Result, ensure};
use libloading::Library;
use std::ffi::c_void;
use std::net::SocketAddrV4;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const COUNTER_STRIKE: u32 = 10;
static ACTIVE: AtomicBool = AtomicBool::new(false);

type Interface = unsafe extern "C" fn() -> *mut c_void;
type Shutdown = unsafe extern "C" fn();
type Terminate = unsafe extern "C" fn(*mut c_void, u32, u16);
type Initiate = unsafe extern "C" fn(*mut c_void, *mut c_void, i32, u64, u32, u16, bool) -> i32;

pub struct SteamRuntime {
    game_dir: PathBuf,
    _library: Library,
    user: Interface,
    shutdown: Shutdown,
    account: u64,
    initiate: Initiate,
    terminate: Terminate,
}

// Keep the signed-in session alive until the socket closes. The opaque
// ticket is used once for connect and never retained on this object.
pub struct SteamSession {
    runtime: Arc<SteamRuntime>,
    server: Option<SocketAddrV4>,
}

fn library_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("TENTACLI_STEAM_API") {
        let path = PathBuf::from(path);
        ensure!(
            path.is_absolute(),
            "TENTACLI_STEAM_API must be an absolute path"
        );
        return Ok(path);
    }
    let name = match (std::env::consts::OS, usize::BITS) {
        ("windows", 64) => "steam_api64.dll",
        ("windows", _) => "steam_api.dll",
        ("macos", _) => "libsteam_api.dylib",
        _ => "libsteam_api.so",
    };
    Ok(std::env::current_exe()?.with_file_name(name))
}

impl SteamRuntime {
    pub fn init() -> Result<Self> {
        let path = library_path()?;
        // SAFETY: Load a trusted Steamworks redistributable from an explicit
        // local path, never a path from the game server. All signatures below
        // match the flat C API in public/steam/steam_api_flat.h. Resolve all
        // symbols before Init and keep their library alive through Shutdown.
        unsafe {
            let lib = Library::new(&path).with_context(|| {
                format!(
                    "Player mode requires the Steamworks library at {} or TENTACLI_STEAM_API",
                    path.display()
                )
            })?;
            // Recent SDKs inline SteamAPI_Init in C++. The flat, no-argument
            // compatibility entry point is still exported by the runtime.
            let init = *lib.get::<unsafe extern "C" fn() -> bool>(b"SteamAPI_InitSafe")?;
            let shutdown = *lib.get::<Shutdown>(b"SteamAPI_Shutdown")?;
            let user = *lib
                .get::<Interface>(b"SteamAPI_SteamUser_v023")
                .or_else(|_| lib.get::<Interface>(b"SteamAPI_SteamUser_v022"))
                .or_else(|_| lib.get::<Interface>(b"SteamAPI_SteamUser_v021"))?;
            let utils = *lib.get::<Interface>(b"SteamAPI_SteamUtils_v010")?;
            let apps = *lib
                .get::<Interface>(b"SteamAPI_SteamApps_v009")
                .or_else(|_| lib.get::<Interface>(b"SteamAPI_SteamApps_v008"))?;
            let owns = *lib.get::<unsafe extern "C" fn(*mut c_void, u32) -> bool>(
                b"SteamAPI_ISteamApps_BIsSubscribedApp",
            )?;
            let install_dir = *lib
                .get::<unsafe extern "C" fn(*mut c_void, u32, *mut u8, u32) -> u32>(
                    b"SteamAPI_ISteamApps_GetAppInstallDir",
                )?;
            let app_id = *lib.get::<unsafe extern "C" fn(*mut c_void) -> u32>(
                b"SteamAPI_ISteamUtils_GetAppID",
            )?;
            let logged_in = *lib.get::<unsafe extern "C" fn(*mut c_void) -> bool>(
                b"SteamAPI_ISteamUser_BLoggedOn",
            )?;
            let steam_id = *lib.get::<unsafe extern "C" fn(*mut c_void) -> u64>(
                b"SteamAPI_ISteamUser_GetSteamID",
            )?;
            let initiate =
                *lib.get::<Initiate>(b"SteamAPI_ISteamUser_InitiateGameConnection_DEPRECATED")?;
            let terminate =
                *lib.get::<Terminate>(b"SteamAPI_ISteamUser_TerminateGameConnection_DEPRECATED")?;
            ensure!(
                !ACTIVE.swap(true, Ordering::AcqRel),
                "Steam session already active"
            );
            if !init() {
                ACTIVE.store(false, Ordering::Release);
                anyhow::bail!(
                    "Start Steam with a licensed Counter-Strike account and set SteamAppId=10 for Tentacli"
                );
            }
            let mut runtime = Self {
                game_dir: PathBuf::new(),
                _library: lib,
                user,
                shutdown,
                terminate,
                account: 0,
                initiate,
            };
            let utils = utils();
            let user = user();
            let apps = apps();
            ensure!(
                !utils.is_null() && app_id(utils) == COUNTER_STRIKE,
                "Steam must be initialized for Counter-Strike (App ID 10)"
            );
            ensure!(
                !user.is_null() && logged_in(user),
                "Player mode requires a signed-in Steam account"
            );
            ensure!(
                !apps.is_null() && owns(apps, COUNTER_STRIKE),
                "The signed-in Steam account needs a Counter-Strike license"
            );
            // Only inspect assets in the local Counter-Strike installation.
            // The game directory in svc_serverinfo is untrusted.
            let mut path = vec![0u8; 4096];
            let length =
                install_dir(apps, COUNTER_STRIKE, path.as_mut_ptr(), path.len() as u32) as usize;
            ensure!(
                (1..path.len()).contains(&length),
                "Steam could not locate Counter-Strike"
            );
            let root = PathBuf::from(std::ffi::CStr::from_bytes_until_nul(&path)?.to_str()?);
            ensure!(
                root.is_absolute(),
                "Steam returned an invalid game directory"
            );
            runtime.game_dir = root
                .join("cstrike")
                .canonicalize()
                .context("Cannot open Steam's cstrike folder")?;
            runtime.account = steam_id(user);
            Ok(runtime)
        }
    }
}

impl Drop for SteamRuntime {
    fn drop(&mut self) {
        // SAFETY: All sessions have closed. This instance owns Init and
        // still holds the library until after the final Shutdown call.
        unsafe { (self.shutdown)() };
        ACTIVE.store(false, Ordering::Release);
    }
}

impl SteamSession {
    pub fn new(runtime: Arc<SteamRuntime>) -> Self {
        Self {
            runtime,
            server: None,
        }
    }

    pub fn game_dir(&self) -> PathBuf {
        self.runtime.game_dir.clone()
    }

    pub fn connect(
        mut self,
        server: SocketAddrV4,
        server_id: u64,
        secure: bool,
    ) -> Result<(Self, u64, Vec<u8>)> {
        // SAFETY: The runtime owns the live Steam API and its library.
        // Obtain the calling thread's current Steam user interface.
        unsafe {
            let user = (self.runtime.user)();
            ensure!(!user.is_null(), "Steam session ended before connecting");
            // Steamworks requires a buffer of at least 2048 bytes. HLDS
            // SV_ConnectClient accepts a positive ticket shorter than 1024.
            let mut blob = vec![0u8; 2048];
            let size = (self.runtime.initiate)(
                user,
                blob.as_mut_ptr().cast(),
                blob.len() as i32,
                server_id,
                u32::from(*server.ip()),
                server.port(),
                secure,
            );
            ensure!(
                size > 0,
                "Steam could not start a Counter-Strike session for this server"
            );
            self.server = Some(server);
            ensure!(
                size < 1024,
                "Steam ticket exceeds the GoldSrc connection limit"
            );
            blob.truncate(size as usize);
            let account = self.runtime.account;
            Ok((self, account, blob))
        }
    }
}

impl Drop for SteamSession {
    fn drop(&mut self) {
        // SAFETY: The runtime remains alive through termination. Steam
        // expects the IP and port in host order.
        unsafe {
            if let Some(server) = self.server {
                let user = (self.runtime.user)();
                if !user.is_null() {
                    (self.runtime.terminate)(user, u32::from(*server.ip()), server.port());
                }
            }
        }
    }
}
