from __future__ import annotations

from dataclasses import dataclass

import torch
import torch.nn as nn


class SmallWorldModel(nn.Module):
    """MLP-based small world model for predicting next field state.
    
    Learns the transition: (state_summary_t, disturbance_z) -> state_summary_t1
    Upgraded from linear model to MLP for Stage 1.5.
    """
    
    def __init__(self, input_dim: int, output_dim: int, hidden_dims: list[int] | None = None):
        super().__init__()
        if hidden_dims is None:
            hidden_dims = [128, 64]  # Default: 2 hidden layers
        
        layers = []
        prev_dim = input_dim
        for hidden_dim in hidden_dims:
            layers.append(nn.Linear(prev_dim, hidden_dim))
            layers.append(nn.ReLU())
            prev_dim = hidden_dim
        layers.append(nn.Linear(prev_dim, output_dim))
        
        self.network = nn.Sequential(*layers)
    
    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.network(x)
    
    def predict(self, state_summary_t: torch.Tensor, disturbance_z: torch.Tensor) -> torch.Tensor:
        """Predict next state summary.
        
        Args:
            state_summary_t: [D] or [1, D] tensor
            disturbance_z: [D] or [1, D] tensor
            
        Returns:
            Predicted next state summary [D]
        """
        x = torch.cat([state_summary_t.flatten(), disturbance_z.flatten()]).unsqueeze(0)
        with torch.no_grad():
            pred = self.network(x)
        return pred.squeeze(0)

