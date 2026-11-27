using System;
using System.Collections.Generic;
using UnityEngine;

namespace DigitalAlchemy.Editor
{
    [Serializable]
    public sealed class DaParamOverride
    {
        public string nodeId;
        public string paramId;
        public string label;
        public string paramType;
        public string group;
        public bool boolVal;
        public int intVal;
        public float floatVal;
        public string stringVal;
    }

    /// <summary>
    /// Unity ScriptableObject referencing a *.dagraph.json file and storing per-asset
    /// parameter overrides and AssetCatalog search folders.
    /// </summary>
    [CreateAssetMenu(fileName = "NewAlchemyGraph", menuName = "Digital Alchemy/Graph Asset")]
    public sealed class DaGraphAsset : ScriptableObject
    {
        [Tooltip("Relative or absolute path to a *.dagraph.json document.")]
        public string graphJsonPath = "examples/landscape-building.dagraph.json";

        public bool overrideSeed;
        public int seedOverride = 42;

        [Range(0, 3)]
        public int lod;

        [Tooltip("Optional Unity Prefab folders indexed into AssetCatalog for Room/Plant placement.")]
        public List<string> assetCatalogFolders = new List<string>();

        public List<DaParamOverride> parameterOverrides = new List<DaParamOverride>();
    }
}
