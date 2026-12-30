//! Fixed installation plan. Driver registration belongs to PawnIO, never to the MSI.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Cancelled,
    Running,
    Unsupported,
    Integrity,
    Registry,
    Location,
    ExistingHelper,
    Occupied,
    Newer,
    Driver(u32),
    Package(u32),
    Access(u32),
    Verify,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Done {
    Installed,
    Restart,
}
pub type Result<T> = std::result::Result<T, Failure>;
impl Failure {
    pub fn detail(self) -> String {
        match self {
            Self::Cancelled => "Du avbröt behörighetsfrågan i Windows. Inga ändringar gjordes.",
            Self::Running => "Stäng alla fönster med Seeberg Temps innan du försöker igen.",
            Self::Unsupported => "Windows 10 version 1809 eller senare på en x64-dator krävs.",
            Self::Integrity =>
                "Kontrollen av installationsfilerna misslyckades. Använd en ny kopia av Seeberg Temps Setup.",
            Self::Registry =>
                "Windows kunde inte bekräfta vilka delar som redan finns. Inget drivrutinspaket ersätts.",
            Self::Location =>
                "Det gick inte att använda den skyddade programmappen. Kontrollera ledigt utrymme och behörigheter.",
            Self::ExistingHelper =>
                "Namnet på CPU-tjänsten används redan av en annan installation. Ingen tjänst har ersatts.",
            Self::Occupied =>
                "Programmappen för Seeberg Temps innehåller redan filer från en okänd installation. Kontrollera mappen först.",
            Self::Newer =>
                "En nyare version av Seeberg Temps är redan installerad. Använd installationsfilen för den versionen.",
            Self::Driver(code) => return format!(
                "PawnIO kunde inte slutföras (kod {code}). Kontrollera Installerade appar. Du kan installera Temps utan CPU-stöd."
            ),
            Self::Package(1618) =>
                "En annan installation pågår. Vänta tills den är klar och försök sedan igen. En installerad PawnIO-drivrutin finns kvar.",
            Self::Package(code) => return format!(
                "Windows Installer rapporterade kod {code}. Om PawnIO installerades finns det kvar under Installerade appar."
            ),
            Self::Access(code) => return format!(
                "Windows kunde inte starta installationen med administratörsbehörighet (kod {code})."
            ),
            Self::Verify =>
                "Windows kunde inte bekräfta alla installerade delar. Kontrollera Installerade appar och kör installationen igen.",
        }.to_owned()
    }
}

pub const fn invocation(cpu: bool) -> &'static str {
    if cpu {
        "--apply-with-cpu"
    } else {
        "--apply-app"
    }
}
pub fn parse(arg: &str) -> Option<bool> {
    if arg == invocation(true) {
        Some(true)
    } else if arg == invocation(false) {
        Some(false)
    } else {
        None
    }
}

// Distinguish cancellation, a pending reboot, a vendor error and a Windows Installer
// error across the UAC process boundary. Windows Installer and vendor errors are DWORDs.
pub fn exit_code(result: Result<Done>) -> u32 {
    match result {
        Ok(Done::Installed) => 0,
        Ok(Done::Restart) => 3010,
        Err(Failure::Cancelled) => 1223,
        Err(Failure::Running) => 61001,
        Err(Failure::Unsupported) => 61002,
        Err(Failure::Integrity) => 61003,
        Err(Failure::Registry) => 61004,
        Err(Failure::Location) => 61005,
        Err(Failure::ExistingHelper) => 61006,
        Err(Failure::Verify) => 61007,
        Err(Failure::Occupied) => 61008,
        Err(Failure::Newer) => 61009,
        Err(Failure::Driver(n)) => 0x1000_0000 | (n & 0x0fff_ffff),
        Err(Failure::Package(n)) => 0x2000_0000 | (n & 0x0fff_ffff),
        Err(Failure::Access(n)) => 0x3000_0000 | (n & 0x0fff_ffff),
    }
}
pub fn from_exit(code: u32) -> Result<Done> {
    match code {
        0 => Ok(Done::Installed),
        3010 => Ok(Done::Restart),
        1223 => Err(Failure::Cancelled),
        61001 => Err(Failure::Running),
        61002 => Err(Failure::Unsupported),
        61003 => Err(Failure::Integrity),
        61004 => Err(Failure::Registry),
        61005 => Err(Failure::Location),
        61006 => Err(Failure::ExistingHelper),
        61007 => Err(Failure::Verify),
        61008 => Err(Failure::Occupied),
        61009 => Err(Failure::Newer),
        x if x >> 28 == 1 => Err(Failure::Driver(x & 0x0fff_ffff)),
        x if x >> 28 == 2 => Err(Failure::Package(x & 0x0fff_ffff)),
        x if x >> 28 == 3 => Err(Failure::Access(x & 0x0fff_ffff)),
        x => Err(Failure::Access(x)),
    }
}

pub trait Backend {
    fn check(&self, cpu: bool) -> Result<()>;
    fn driver_present(&self) -> Result<bool>;
    fn install_driver(&mut self) -> Result<u32>;
    fn install_package(&mut self, cpu: bool) -> Result<u32>;
    fn confirm(&self, cpu: bool) -> Result<()>;
}
pub fn run(backend: &mut impl Backend, cpu: bool) -> Result<Done> {
    backend.check(cpu)?;
    let mut restart = false;
    if cpu && !backend.driver_present()? {
        match backend.install_driver()? {
            0 if backend.driver_present()? => (),
            0 => return Err(Failure::Verify),
            3010 => restart = true,
            code => return Err(Failure::Driver(code)),
        }
    }
    match backend.install_package(cpu)? {
        0 => (),
        3010 => restart = true,
        code => return Err(Failure::Package(code)),
    }
    if restart {
        Ok(Done::Restart)
    } else {
        backend.confirm(cpu)?;
        Ok(Done::Installed)
    }
}

/// All MSI properties are static. User input is never added to an MSI command line.
pub fn options(cpu: bool, installed: bool, had_helper: bool) -> String {
    let mut text = String::from("REBOOT=ReallySuppress MSIRESTARTMANAGERCONTROL=Disable");
    match (cpu, installed, had_helper) {
        (true, false, _) => text.push_str(" ADDLOCAL=Temps,Cpu"),
        (false, false, _) => text.push_str(" ADDLOCAL=Temps"),
        (true, true, true) => text.push_str(" REINSTALL=Temps,Cpu REINSTALLMODE=vamus"),
        (true, true, false) => text.push_str(" REINSTALL=Temps REINSTALLMODE=amus ADDLOCAL=Cpu"),
        (false, true, true) => text.push_str(" REINSTALL=Temps REINSTALLMODE=vamus REMOVE=Cpu"),
        (false, true, false) => text.push_str(" REINSTALL=Temps REINSTALLMODE=vamus"),
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Mock {
        has: bool,
        unknown: bool,
        busy: bool,
        fail_check: bool,
        driver: u32,
        msi: u32,
        installs: usize,
        apps: Vec<bool>,
        missing_after: bool,
    }
    impl Backend for Mock {
        fn check(&self, _: bool) -> Result<()> {
            if self.busy {
                Err(Failure::Running)
            } else if self.fail_check {
                Err(Failure::Integrity)
            } else {
                Ok(())
            }
        }
        fn driver_present(&self) -> Result<bool> {
            if self.unknown {
                Err(Failure::Registry)
            } else {
                Ok(self.has)
            }
        }
        fn install_driver(&mut self) -> Result<u32> {
            self.installs += 1;
            self.has = self.driver == 0 && !self.missing_after;
            Ok(self.driver)
        }
        fn install_package(&mut self, cpu: bool) -> Result<u32> {
            self.apps.push(cpu);
            Ok(self.msi)
        }
        fn confirm(&self, _: bool) -> Result<()> {
            Ok(())
        }
    }
    #[test]
    fn new_install_then_retry_reuses_existing_driver() {
        let mut b = Mock::default();
        assert_eq!(run(&mut b, true), Ok(Done::Installed));
        assert_eq!(run(&mut b, true), Ok(Done::Installed));
        assert_eq!(b.installs, 1);
        assert_eq!(b.apps, [true, true]);
    }
    #[test]
    fn app_alone_does_not_even_need_driver_detection() {
        let mut b = Mock {
            unknown: true,
            ..Default::default()
        };
        assert_eq!(run(&mut b, false), Ok(Done::Installed));
        assert_eq!(b.installs, 0);
        assert_eq!(b.apps, [false]);
    }
    #[test]
    fn preflight_and_detection_fail_closed() {
        for mut b in [
            Mock {
                busy: true,
                ..Default::default()
            },
            Mock {
                unknown: true,
                ..Default::default()
            },
            Mock {
                fail_check: true,
                ..Default::default()
            },
        ] {
            assert!(run(&mut b, true).is_err());
            assert!(b.apps.is_empty() && b.installs == 0);
        }
    }
    #[test]
    fn no_false_success_when_driver_fails_or_is_missing() {
        for mut b in [
            Mock {
                driver: 1603,
                ..Default::default()
            },
            Mock {
                missing_after: true,
                ..Default::default()
            },
        ] {
            assert!(run(&mut b, true).is_err());
            assert!(b.apps.is_empty());
        }
    }
    #[test]
    fn pending_restart_and_partial_install() {
        for mut b in [
            Mock {
                driver: 3010,
                ..Default::default()
            },
            Mock {
                msi: 3010,
                ..Default::default()
            },
        ] {
            assert_eq!(run(&mut b, true), Ok(Done::Restart));
            assert_eq!(b.apps, [true]);
        }
        let mut b = Mock {
            msi: 1618,
            ..Default::default()
        };
        assert_eq!(run(&mut b, true), Err(Failure::Package(1618)));
        b.msi = 0;
        assert!(run(&mut b, true).is_ok());
        assert_eq!(b.installs, 1);
    }
    #[test]
    fn keep_remove_and_add_are_independent() {
        assert!(options(true, false, false).ends_with("ADDLOCAL=Temps,Cpu"));
        assert!(options(false, false, false).ends_with("ADDLOCAL=Temps"));
        assert!(options(true, true, false).ends_with("ADDLOCAL=Cpu"));
        assert!(options(true, true, true).contains("REINSTALL=Temps,Cpu"));
        assert!(options(false, true, true).ends_with("REMOVE=Cpu"));
        assert!(!options(false, true, false).contains("Cpu"));
    }
    #[test]
    fn process_statuses_survive_uac_boundary() {
        for v in [
            Ok(Done::Installed),
            Ok(Done::Restart),
            Err(Failure::Driver(1603)),
            Err(Failure::Package(1618)),
            Err(Failure::Access(5)),
            Err(Failure::Cancelled),
            Err(Failure::Integrity),
            Err(Failure::Newer),
            Err(Failure::Occupied),
            Err(Failure::ExistingHelper),
        ] {
            assert_eq!(from_exit(exit_code(v)), v);
        }
        for state in [true, false] {
            assert_eq!(parse(invocation(state)), Some(state));
        }
        assert!(parse("--apply-app path").is_none());
        assert!(from_exit(12345).is_err());
    }
}
