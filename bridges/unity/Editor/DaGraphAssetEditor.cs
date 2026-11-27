using System;
using System.IO;
using UnityEditor;
using UnityEngine;

namespace DigitalAlchemy.Editor
{
    /// <summary>
    /// Custom Inspector for DaGraphAsset: validates and executes *.dagraph.json graphs
    /// natively via da_ffi P/Invoke with live progress feedback.
    /// </summary>
    [CustomEditor(typeof(DaGraphAsset))]
    public sealed class DaGraphAssetEditor : UnityEditor.Editor
    {
        private static DaEngineClient _engine;

        private static DaEngineClient GetEngine()
        {
            _engine ??= new DaEngineClient();
            return _engine;
        }

        public override void OnInspectorGUI()
        {
            DrawDefaultInspector();
            var asset = (DaGraphAsset)target;

            EditorGUILayout.Space();
            using (new EditorGUILayout.HorizontalScope())
            {
                if (GUILayout.Button("Validate Graph"))
                    RunValidate(asset);

                if (GUILayout.Button("Generate Scene"))
                    RunGenerate(asset);
            }
        }

        private static void RunValidate(DaGraphAsset asset)
        {
            try
            {
                string graphJson = File.ReadAllText(asset.graphJsonPath);
                string diags = GetEngine().ValidateGraphJson(graphJson);
                Debug.Log($"[DA] Validation diagnostics: {diags}");
            }
            catch (Exception ex)
            {
                Debug.LogError($"[DA] Validation failed: {ex.Message}");
            }
        }

        private static void RunGenerate(DaGraphAsset asset)
        {
            try
            {
                string graphJson = File.ReadAllText(asset.graphJsonPath);
                string catalogJson = DaCatalogScanner.ScanFoldersToJson(asset.assetCatalogFolders);
                string hostInputsJson = $"{{\"asset_catalogs\":{{\"default_catalog\":{catalogJson}}}}}";

                DaProgressCallback cb = (frac, stagePtr, _) =>
                {
                    string stage = stagePtr != IntPtr.Zero
                        ? System.Runtime.InteropServices.Marshal.PtrToStringUTF8(stagePtr)
                        : "Generating...";
                    if (EditorUtility.DisplayCancelableProgressBar("Digital Alchemy", stage, frac))
                        GetEngine().CancelAll();
                };

                try
                {
                    using DaExecResult result = GetEngine().ExecuteGraphJson(
                        graphJson, hostInputsJson, (byte)asset.lod, cb);
                    string graphId = Path.GetFileNameWithoutExtension(asset.graphJsonPath).Replace(".", "_");
                    GameObject root = DaSceneSync.Sync(graphId, result);
                    Selection.activeGameObject = root;
                    Debug.Log($"[DA] Generated scene under '{root.name}'.");
                }
                finally
                {
                    EditorUtility.ClearProgressBar();
                }
            }
            catch (Exception ex)
            {
                Debug.LogError($"[DA] Generation failed: {ex.Message}");
            }
        }
    }
}
