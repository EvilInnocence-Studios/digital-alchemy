using System.Collections.Generic;
using System.Text;
using UnityEditor;
using UnityEngine;

namespace DigitalAlchemy.Editor
{
    /// <summary>
    /// Scans configured Unity Prefab folders and produces canonical AssetCatalog JSON
    /// (bounds in RH Y-Up meters + Unity asset labels as semantic tags).
    /// </summary>
    public static class DaCatalogScanner
    {
        public static string ScanFoldersToJson(IEnumerable<string> folders)
        {
            var sb = new StringBuilder();
            sb.Append("{\"schema_version\":\"1.0.0\",\"host\":\"unity\",\"assets\":[");

            var folderList = new List<string>();
            if (folders != null)
            {
                foreach (string f in folders)
                {
                    if (!string.IsNullOrWhiteSpace(f) && AssetDatabase.IsValidFolder(f))
                        folderList.Add(f);
                }
            }

            if (folderList.Count > 0)
            {
                string[] guids = AssetDatabase.FindAssets("t:Prefab", folderList.ToArray());
                bool first = true;
                foreach (string guid in guids)
                {
                    string assetPath = AssetDatabase.GUIDToAssetPath(guid);
                    var prefab = AssetDatabase.LoadAssetAtPath<GameObject>(assetPath);
                    if (prefab == null) continue;

                    Bounds b = ComputeBounds(prefab);
                    string[] labels = AssetDatabase.GetLabels(prefab);

                    if (!first) sb.Append(',');
                    first = false;

                    // Convert Unity LH bounds to canonical RH (negate Z, swap min/max Z).
                    float minX = b.min.x, minY = b.min.y, minZ = -b.max.z;
                    float maxX = b.max.x, maxY = b.max.y, maxZ = -b.min.z;

                    sb.Append('{');
                    sb.Append($"\"uri\":\"unity://{Escape(assetPath)}\",");
                    sb.Append($"\"name\":\"{Escape(prefab.name)}\",");
                    sb.Append("\"tags\":[");
                    for (int i = 0; i < labels.Length; i++)
                    {
                        if (i > 0) sb.Append(',');
                        sb.Append($"\"{Escape(labels[i])}\"");
                    }
                    sb.Append("],");
                    sb.Append($"\"bounds_min\":[{minX:F4},{minY:F4},{minZ:F4}],");
                    sb.Append($"\"bounds_max\":[{maxX:F4},{maxY:F4},{maxZ:F4}],");
                    sb.Append("\"pivot\":[0,0,0]");
                    sb.Append('}');
                }
            }

            sb.Append("]}");
            return sb.ToString();
        }

        private static Bounds ComputeBounds(GameObject prefab)
        {
            var renderers = prefab.GetComponentsInChildren<Renderer>();
            if (renderers.Length == 0) return new Bounds(Vector3.zero, Vector3.one);
            Bounds b = renderers[0].bounds;
            for (int i = 1; i < renderers.Length; i++) b.Encapsulate(renderers[i].bounds);
            return b;
        }

        private static string Escape(string s) => s.Replace("\\", "\\\\").Replace("\"", "\\\"");
    }
}
