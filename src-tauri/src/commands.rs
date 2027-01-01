//! Tauri commands of the settings panel; see docs/settings-ui-api.md. All are
//! `async`, so none runs on the UI thread.

use crate::languages::{LanguageList, Status};
use crate::settings::{
    ApiError, Ctx, InstructionList, InstructionText, Pack, PackLanguages, ProfileInput,
    SettingsUpdate, SettingsView, Suspension,
};
use tauri::{Builder, Manager, Runtime, State};
use tauri_plugin_opener::OpenerExt;

/// The context of the running app: the real config folder, then the models
/// bundled with it.
pub fn app_ctx<R: Runtime>(app: &impl Manager<R>) -> Ctx {
    let config_dir = crate::config::config_dir();
    let mut model_dirs = vec![config_dir.join("models")];
    model_dirs.extend(app.path().resource_dir().ok().map(|d| d.join("models")));
    Ctx::new(config_dir, model_dirs)
}

/// Runs file and model work on a thread made for blocking.
async fn blocking<T: Send + 'static>(
    ctx: State<'_, Ctx>,
    work: impl FnOnce(Ctx) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let ctx = ctx.inner().clone();
    tauri::async_runtime::spawn_blocking(move || work(ctx))
        .await
        .unwrap_or_else(|_| Err(ApiError::new("internal", "The operation failed")))
}

#[tauri::command(rename_all = "snake_case")]
async fn get_settings(ctx: State<'_, Ctx>) -> Result<SettingsView, ApiError> {
    blocking(ctx, |c| Ok(c.view())).await
}

#[tauri::command]
async fn open_config_folder<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), ApiError> {
    if app.try_state::<tauri_plugin_opener::Opener<R>>().is_none() {
        return Err(ApiError::new(
            "unavailable",
            "The file manager is not available",
        ));
    }
    app.opener()
        .open_path(crate::config::config_dir().to_string_lossy(), None::<&str>)
        .map_err(|_| ApiError::new("io", "Could not open the config folder"))
}

#[tauri::command]
async fn close_settings_window<R: Runtime>(
    window: tauri::WebviewWindow<R>,
) -> Result<(), ApiError> {
    if window.label() != crate::window::LABEL {
        return Err(ApiError::new(
            "unavailable",
            "This is not the settings window",
        ));
    }
    // The native close request already ran the page's unsaved-changes check.
    window
        .destroy()
        .map_err(|_| ApiError::new("io", "Could not close the settings window"))
}

#[tauri::command(rename_all = "snake_case")]
async fn save_settings(
    ctx: State<'_, Ctx>,
    settings: SettingsUpdate,
) -> Result<SettingsView, ApiError> {
    blocking(ctx, move |c| c.save(settings)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn suspend_hotkeys(ctx: State<'_, Ctx>) -> Result<Suspension, ApiError> {
    blocking(ctx, |c| c.suspend_hotkeys()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn resume_hotkeys(ctx: State<'_, Ctx>) -> Result<(), ApiError> {
    blocking(ctx, |c| c.resume_hotkeys()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn set_profile_key(
    ctx: State<'_, Ctx>,
    profile_id: String,
    key: String,
) -> Result<SettingsView, ApiError> {
    blocking(ctx, move |c| c.set_key(&profile_id, &key)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn remove_profile_key(
    ctx: State<'_, Ctx>,
    profile_id: String,
) -> Result<SettingsView, ApiError> {
    blocking(ctx, move |c| c.remove_key(&profile_id)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn test_connection(
    ctx: State<'_, Ctx>,
    profile: ProfileInput,
    key: Option<String>,
    proxy_url: Option<String>,
) -> Result<(), ApiError> {
    let ctx = ctx.inner().clone();
    ctx.test_connection(&profile, key.as_deref(), proxy_url.as_deref())
        .await
}

#[tauri::command(rename_all = "snake_case")]
async fn list_packs(ctx: State<'_, Ctx>) -> Result<Vec<Pack>, ApiError> {
    blocking(ctx, |c| c.packs()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn list_pack_languages(
    ctx: State<'_, Ctx>,
    model: String,
) -> Result<PackLanguages, ApiError> {
    blocking(ctx, move |c| c.languages(&model)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn list_instructions(ctx: State<'_, Ctx>) -> Result<InstructionList, ApiError> {
    blocking(ctx, |c| c.instructions()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn read_instruction(
    ctx: State<'_, Ctx>,
    name: Option<String>,
) -> Result<InstructionText, ApiError> {
    blocking(ctx, move |c| c.read_instruction(name.as_deref())).await
}

#[tauri::command(rename_all = "snake_case")]
async fn save_instruction(
    ctx: State<'_, Ctx>,
    name: Option<String>,
    content: String,
) -> Result<(), ApiError> {
    blocking(ctx, move |c| c.save_instruction(name.as_deref(), &content)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn create_instruction(
    ctx: State<'_, Ctx>,
    name: String,
    content: String,
) -> Result<InstructionList, ApiError> {
    blocking(ctx, move |c| c.create_instruction(&name, &content)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn rename_instruction(
    ctx: State<'_, Ctx>,
    from: String,
    to: String,
) -> Result<InstructionList, ApiError> {
    blocking(ctx, move |c| c.rename_instruction(&from, &to)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn delete_instruction(
    ctx: State<'_, Ctx>,
    name: String,
) -> Result<InstructionList, ApiError> {
    blocking(ctx, move |c| c.delete_instruction(&name)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn select_instruction(
    ctx: State<'_, Ctx>,
    name: String,
) -> Result<InstructionList, ApiError> {
    blocking(ctx, move |c| c.select_instruction(&name)).await
}

#[tauri::command(rename_all = "snake_case")]
async fn reset_default_instruction(ctx: State<'_, Ctx>) -> Result<(), ApiError> {
    blocking(ctx, |c| c.reset_default_instruction()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn list_languages(ctx: State<'_, Ctx>) -> Result<LanguageList, ApiError> {
    blocking(ctx, |c| c.list_languages()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn choose_language(
    ctx: State<'_, Ctx>,
    language: String,
    pack: Option<String>,
) -> Result<Status, ApiError> {
    blocking(ctx, move |c| c.choose(&language, pack.as_deref())).await
}

#[tauri::command(rename_all = "snake_case")]
async fn download_status(ctx: State<'_, Ctx>) -> Result<Status, ApiError> {
    blocking(ctx, |c| c.download_status()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn cancel_download(ctx: State<'_, Ctx>) -> Result<Status, ApiError> {
    blocking(ctx, |c| c.cancel_download()).await
}

#[tauri::command(rename_all = "snake_case")]
async fn remove_language_pack(ctx: State<'_, Ctx>, pack: String) -> Result<LanguageList, ApiError> {
    blocking(ctx, move |c| c.remove_language_pack(&pack)).await
}

/// Adds the commands. The app must also manage a `Ctx`.
pub fn register<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder.invoke_handler(tauri::generate_handler![
        get_settings,
        open_config_folder,
        close_settings_window,
        save_settings,
        suspend_hotkeys,
        resume_hotkeys,
        set_profile_key,
        remove_profile_key,
        test_connection,
        list_packs,
        list_pack_languages,
        list_instructions,
        read_instruction,
        save_instruction,
        create_instruction,
        rename_instruction,
        delete_instruction,
        select_instruction,
        reset_default_instruction,
        list_languages,
        choose_language,
        download_status,
        cancel_download,
        remove_language_pack,
    ])
}
