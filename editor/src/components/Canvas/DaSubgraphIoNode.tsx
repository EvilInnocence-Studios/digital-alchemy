import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { portColor } from "../../types/schema";
import {
  SUBGRAPH_ADD_INPUT_HANDLE,
  SUBGRAPH_ADD_OUTPUT_HANDLE,
} from "../../store/subgraphOps";

export interface DaSubgraphIoPort {
  name: string;
  type: string;
}

export interface DaSubgraphIoData extends Record<string, unknown> {
  kind: "inputs" | "outputs";
  ports: DaSubgraphIoPort[];
}

export type DaSubgraphIoFlowNode = Node<DaSubgraphIoData, "daSubgraphIo">;

export function DaSubgraphIoNode({ data }: NodeProps<DaSubgraphIoFlowNode>) {
  const isInputs = data.kind === "inputs";

  return (
    <div className="da-io-card">
      <div className="da-io-hdr">
        <span>{isInputs ? "Subgraph Inputs" : "Subgraph Outputs"}</span>
      </div>
      <div className="da-io-ports">
        {data.ports.map((p) => (
          <div
            key={p.name}
            className={`da-port-row${isInputs ? " io-out" : " io-in"}`}
            title={`${p.name} (${p.type})`}
          >
            {!isInputs && (
              <Handle
                type="target"
                position={Position.Left}
                id={`in:${p.name}`}
                className="da-handle"
                style={{ background: portColor(p.type), left: -6, top: "50%" }}
              />
            )}
            <span>{p.name}</span>
            {isInputs && (
              <Handle
                type="source"
                position={Position.Right}
                id={`out:${p.name}`}
                className="da-handle"
                style={{ background: portColor(p.type), right: -6, top: "50%" }}
              />
            )}
          </div>
        ))}

        {/* Virtual + Expose handle so artists can drag any internal port here to promote it */}
        <div
          className={`da-port-row io-add${isInputs ? " io-out" : " io-in"}`}
          title={
            isInputs
              ? "Drag from here to an inner node's input port to expose a new Subgraph Input"
              : "Drag an inner node's output port here to expose a new Subgraph Output"
          }
        >
          {!isInputs && (
            <Handle
              type="target"
              position={Position.Left}
              id={`in:${SUBGRAPH_ADD_OUTPUT_HANDLE}`}
              className="da-handle io-add-handle"
              style={{ left: -6, top: "50%" }}
            />
          )}
          <span>{isInputs ? "+ Expose Input" : "+ Expose Output"}</span>
          {isInputs && (
            <Handle
              type="source"
              position={Position.Right}
              id={`out:${SUBGRAPH_ADD_INPUT_HANDLE}`}
              className="da-handle io-add-handle"
              style={{ right: -6, top: "50%" }}
            />
          )}
        </div>
      </div>
    </div>
  );
}
