from __future__ import annotations

from dataclasses import dataclass

import torch
import torch.nn as nn
import torch.optim as optim

from .buffer import TransitionBuffer
from .model import SmallWorldModel


@dataclass
class TrainingConfig:
    """Configuration for training the small world model."""
    learning_rate: float = 0.001
    batch_size: int = 32
    epochs: int = 100
    validation_split: float = 0.2
    hidden_dims: list[int] | None = None


def train_small_world_model(
    buffer: TransitionBuffer,
    *,
    config: TrainingConfig | None = None,
) -> tuple[SmallWorldModel, float, dict[str, list[float]]]:
    """Train MLP-based small world model.
    
    Args:
        buffer: Buffer containing (state_t, z, state_t1) transitions
        config: Training configuration (uses defaults if None)
        
    Returns:
        (trained_model, final_loss, training_history)
    """
    if config is None:
        config = TrainingConfig()
    
    if not buffer.samples:
        raise ValueError("transition buffer is empty")
    
    # Prepare data
    X = torch.stack([
        torch.cat([
            torch.as_tensor(s["state_summary_t"], dtype=torch.float32),
            torch.as_tensor(s["disturbance_z"], dtype=torch.float32)
        ])
        for s in buffer.samples
    ])  # [N, input_dim]
    
    Y = torch.stack([
        torch.as_tensor(s["state_summary_t1"], dtype=torch.float32)
        for s in buffer.samples
    ])  # [N, output_dim]
    
    # Train/validation split
    n_val = int(len(X) * config.validation_split)
    n_train = len(X) - n_val
    
    X_train, X_val = X[:n_train], X[n_train:]
    Y_train, Y_val = Y[:n_train], Y[n_train:]
    
    # Create model
    input_dim = X.shape[1]
    output_dim = Y.shape[1]
    model = SmallWorldModel(input_dim, output_dim, config.hidden_dims)
    
    # Training setup
    optimizer = optim.Adam(model.parameters(), lr=config.learning_rate)
    criterion = nn.MSELoss()
    
    history = {"train_loss": [], "val_loss": []}
    
    # Training loop
    model.train()
    for epoch in range(config.epochs):
        # Mini-batch training
        total_loss = 0.0
        n_batches = 0
        
        for i in range(0, len(X_train), config.batch_size):
            X_batch = X_train[i:i + config.batch_size]
            Y_batch = Y_train[i:i + config.batch_size]
            
            optimizer.zero_grad()
            Y_pred = model(X_batch)
            loss = criterion(Y_pred, Y_batch)
            loss.backward()
            optimizer.step()
            
            total_loss += loss.item()
            n_batches += 1
        
        avg_train_loss = total_loss / max(n_batches, 1)
        history["train_loss"].append(avg_train_loss)
        
        # Validation
        model.eval()
        with torch.no_grad():
            Y_val_pred = model(X_val)
            val_loss = criterion(Y_val_pred, Y_val).item()
            history["val_loss"].append(val_loss)
        model.train()
    
    # Final loss
    model.eval()
    with torch.no_grad():
        Y_pred = model(X)
        final_loss = float(criterion(Y_pred, Y).item())
    
    return model, final_loss, history
