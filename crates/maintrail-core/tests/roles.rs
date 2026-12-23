use maintrail_core::structure::{Role, classify_file, classify_folder};

#[test]
fn files_get_roles_from_names_then_folders() {
    let cases = [
        ("src/admin.controller.ts", Role::Controller),
        ("src/AdminController.ts", Role::Controller),
        ("src/x/admin.registry.ts", Role::Registry),
        ("src/api/admin.routes.ts", Role::Router),
        ("src/auth_middleware.py", Role::Middleware),
        ("src/hooks/useAuth.ts", Role::Hook),
        ("src/useAuth.ts", Role::Hook),
        ("src/string.utils.ts", Role::Util),
        ("src/pages/Home.tsx", Role::Page),
        ("src/components/Button.tsx", Role::Component),
        ("src/services/mail.ts", Role::Service),
        ("src/services/index.ts", Role::Service),
        ("src/misc/thing.ts", Role::Other),
        ("src/user.model.ts", Role::Model),
        // The file name beats the folder.
        ("src/services/admin.controller.ts", Role::Controller),
        ("src/user.ts", Role::Other),
        // Declaration files, types, schema, config (filename/stem/suffix).
        ("src/global.d.ts", Role::Types),
        ("src/env.d.mts", Role::Types),
        ("src/types.d.cts", Role::Types),
        ("src/services/api.d.ts", Role::Types),
        ("src/user.types.ts", Role::Types),
        ("src/UserTypes.ts", Role::Types),
        ("src/types.ts", Role::Types),
        ("src/components/types.ts", Role::Types),
        ("src/types/user.ts", Role::Types),
        ("src/user.schema.ts", Role::Schema),
        ("src/UserSchema.ts", Role::Schema),
        ("src/schema.ts", Role::Schema),
        ("src/types/user.schema.ts", Role::Schema),
        ("src/schemas/user.ts", Role::Schema),
        ("src/schema/order.ts", Role::Schema),
        ("vite.config.ts", Role::Config),
        ("next.config.mjs", Role::Config),
        ("src/app.config.dev.ts", Role::Config),
        ("src/config.ts", Role::Config),
        ("src/env.ts", Role::Config),
        ("src/config/db.ts", Role::Config),
        ("src/configs/app.ts", Role::Config),
        // Exact-stem matching for Next.js App/Pages conventions.
        ("app/page.tsx", Role::Page),
        ("app/dashboard/layout.tsx", Role::Layout),
        ("app/api/users/route.ts", Role::Router),
        ("src/services/route.ts", Role::Router),
        ("src/services/page.tsx", Role::Page),
        ("src/services/layout.tsx", Role::Layout),
        ("pages/index.tsx", Role::Page),
        // Hook prefix still beats role suffixes.
        ("src/hooks/useConfig.ts", Role::Hook),
        ("src/useSchema.ts", Role::Hook),
    ];
    for (path, role) in cases {
        assert_eq!(classify_file(path), role, "{path}");
    }
}

#[test]
fn folders_take_their_name_then_their_files_role_else_mixed() {
    assert_eq!(
        classify_folder("src/controllers", &[Role::Other]),
        Role::Controller
    );
    assert_eq!(
        classify_folder("src/admin", &[Role::Service, Role::Service]),
        Role::Service
    );
    assert_eq!(
        classify_folder("src/admin", &[Role::Service, Role::Router]),
        Role::Mixed
    );
    assert_eq!(
        classify_folder("src/admin", &[Role::Other, Role::Other]),
        Role::Mixed
    );
    assert_eq!(classify_folder("src/admin", &[]), Role::Mixed);
}

#[test]
fn roles_have_the_documented_columns() {
    assert!(Role::Entry.column() < Role::Middleware.column());
    assert!(Role::Router.column() < Role::Controller.column());
    assert!(Role::Controller.column() < Role::Registry.column());
    assert!(Role::Registry.column() < Role::Service.column());
    assert!(Role::Service.column() < Role::Repository.column());
    assert!(Role::Repository.column() < Role::Util.column());
    assert!(Role::Page.column() < Role::Component.column());
    assert!(Role::Component.column() < Role::Hook.column());
    assert_eq!(Role::Schema.column(), Some(7));
    assert_eq!(Role::Config.column(), Some(8));
    assert_eq!(Role::Types.column(), Some(9));
    assert_eq!(Role::Barrel.column(), None);
    assert_eq!(Role::Other.column(), None);
    assert_eq!(Role::Mixed.column(), None);
    let all = [
        Role::Entry,
        Role::Middleware,
        Role::Router,
        Role::Controller,
        Role::Registry,
        Role::Service,
        Role::Repository,
        Role::Model,
        Role::Util,
        Role::Page,
        Role::Layout,
        Role::Component,
        Role::Hook,
        Role::Store,
        Role::Api,
        Role::Schema,
        Role::Config,
        Role::Types,
        Role::Barrel,
        Role::Other,
        Role::Mixed,
    ];
    assert_eq!(all.len(), 21);
    assert_eq!(serde_json::to_value(Role::Schema).unwrap(), "schema");
    assert_eq!(serde_json::to_value(Role::Config).unwrap(), "config");
    assert_eq!(serde_json::to_value(Role::Types).unwrap(), "types");
    assert_eq!(serde_json::to_value(Role::Barrel).unwrap(), "barrel");
}
