import type { LineageGraph } from "../api";

export const FAMILY_GRAPH: LineageGraph = {
  focus: "hf:Qwen/Qwen2.5-7B-Instruct",
  offline: false,
  note: "",
  nodes: [
    { id: "hf:Qwen/Qwen2.5-7B", label: "Qwen/Qwen2.5-7B", installed: false, downloads: 5_200_000, family: "qwen2" },
    { id: "hf:Qwen/Qwen2.5-7B-Instruct", label: "Qwen/Qwen2.5-7B-Instruct", installed: false, downloads: 4_200_000, family: "qwen2" },
    { id: "ollama::qwen2.5:7b", label: "qwen2.5:7b", installed: true, downloads: null, family: "qwen2" },
    { id: "hf:Qwen/Qwen2.5-7B-Instruct-GGUF", label: "Qwen/Qwen2.5-7B-Instruct-GGUF", installed: false, downloads: 900_000, family: null },
    { id: "hf:Ada/qwen-lora", label: "Ada/qwen-lora", installed: false, downloads: 12_000, family: null },
  ],
  links: [
    {
      childId: "hf:Qwen/Qwen2.5-7B-Instruct",
      parentId: "hf:Qwen/Qwen2.5-7B",
      relation: "finetune",
      citation: "Hugging Face tag `base_model:finetune:Qwen/Qwen2.5-7B` on Qwen/Qwen2.5-7B-Instruct",
      inferred: false,
    },
    {
      childId: "ollama::qwen2.5:7b",
      parentId: "hf:Qwen/Qwen2.5-7B-Instruct",
      relation: "quantized",
      citation: "Ollama details.parent_model `qwen2.5` and quantization_level `Q4_K_M`",
      inferred: false,
    },
    {
      childId: "hf:Qwen/Qwen2.5-7B-Instruct-GGUF",
      parentId: "hf:Qwen/Qwen2.5-7B-Instruct",
      relation: "quantized",
      citation: "Hugging Face tag `base_model:quantized:Qwen/Qwen2.5-7B-Instruct` on Qwen/Qwen2.5-7B-Instruct-GGUF",
      inferred: false,
    },
    {
      childId: "hf:Ada/qwen-lora",
      parentId: "hf:Qwen/Qwen2.5-7B-Instruct",
      relation: "adapter",
      citation: "Hugging Face tag `base_model:Org/Base` on Ada/qwen-lora. The card does not name the relation, so this is inferred as an adapter.",
      inferred: true,
    },
  ],
};

export const LIBRARY_GRAPH: LineageGraph = {
  focus: null,
  offline: false,
  note: "",
  nodes: [
    ...FAMILY_GRAPH.nodes,
    { id: "hf:meta-llama/Llama-3.1-8B", label: "meta-llama/Llama-3.1-8B", installed: false, downloads: 3_100_000, family: "llama" },
    { id: "ollama::llama3.1:8b", label: "llama3.1:8b", installed: true, downloads: null, family: "llama" },
    { id: "hf:Org/Merged", label: "Org/Merged", installed: false, downloads: 40_000, family: null },
    { id: "ollama::phi3:mini", label: "phi3:mini", installed: true, downloads: null, family: "phi3" },
  ],
  links: [
    ...FAMILY_GRAPH.links,
    {
      childId: "ollama::llama3.1:8b",
      parentId: "hf:meta-llama/Llama-3.1-8B",
      relation: "quantized",
      citation: "Ollama details.parent_model `llama3.1` and quantization_level `Q4_K_M`",
      inferred: false,
    },
    {
      childId: "hf:Org/Merged",
      parentId: "hf:Qwen/Qwen2.5-7B",
      relation: "merge",
      citation: "Hugging Face tag `base_model:merge:Qwen/Qwen2.5-7B` on Org/Merged",
      inferred: false,
    },
    {
      childId: "hf:Org/Merged",
      parentId: "hf:meta-llama/Llama-3.1-8B",
      relation: "merge",
      citation: "Hugging Face tag `base_model:merge:meta-llama/Llama-3.1-8B` on Org/Merged",
      inferred: false,
    },
  ],
};
