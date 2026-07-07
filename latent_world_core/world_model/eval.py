from __future__ import annotations

import torch

from .buffer import TransitionBuffer
from .model import SmallWorldModel


def evaluate_small_world_model(model: SmallWorldModel, buffer: TransitionBuffer) -> dict[str, float]:
    """Evaluate small world model on buffer data.
    
    Args:
        model: Trained SmallWorldModel (nn.Module)
        buffer: Buffer with transition data
        
    Returns:
        Dict with loss metrics
    """
    model.eval()
    errors = []
    
    with torch.no_grad():
        for sample in buffer.samples:
            x = torch.cat([
                torch.as_tensor(sample["state_summary_t"], dtype=torch.float32),
                torch.as_tensor(sample["disturbance_z"], dtype=torch.float32)
            ]).unsqueeze(0)
            
            y = torch.as_tensor(sample["state_summary_t1"], dtype=torch.float32)
            
            pred = model(x).squeeze(0)
            errors.append(float(((pred - y) ** 2).mean().item()))
    
    return {
        "loss": float(sum(errors) / max(len(errors), 1)),
        "known_error": float(errors[0]) if errors else 0.0,
        "novel_error": float(max(errors) if errors else 0.0),
    }

