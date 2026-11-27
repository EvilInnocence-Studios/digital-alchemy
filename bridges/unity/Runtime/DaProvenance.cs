using UnityEngine;

namespace DigitalAlchemy
{
    /// <summary>
    /// Provenance metadata attached to every GameObject managed by the DA Unity Bridge
    /// for non-destructive incremental re-generation.
    /// </summary>
    [DisallowMultipleComponent]
    public sealed class DaProvenance : MonoBehaviour
    {
        public string graphId;
        public string nodeId;
        public string contentHash;
    }
}
