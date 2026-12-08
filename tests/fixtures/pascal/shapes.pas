{ XRef - a Delphi-mode Free Pascal program for the DWARF, float and class tests.
  Copyright (c) 2026 Alexander Panasenko
  Contact: alex@prod.codes
  Author: https://prod.codes/about/
  Project: https://github.com/alex09x/xref
  SPDX-License-Identifier: MIT OR Apache-2.0 }
program shapes;

{$mode delphi}
{$M+}

type
  TShape = class
  private
    FScale: Double;
    FLimit: Integer;
  public
    function Area: Double; virtual;
    function Signed(Value: Double): Double;
  published
    property Scale: Double read FScale write FScale;
    property Limit: Integer read FLimit write FLimit;
  end;

  TCircle = class(TShape)
  private
    FRadius: Double;
  public
    function Area: Double; override;
  published
    property Radius: Double read FRadius write FRadius;
  end;

function TShape.Area: Double;
begin
  Result := FScale;
end;

function TShape.Signed(Value: Double): Double;
begin
  if Value > FLimit then
    Result := -Value * FScale
  else
    Result := Abs(Value) * FScale;
end;

function TCircle.Area: Double;
begin
  Result := FRadius * FRadius * 3.14159 * FScale;
end;

function Total(const Shapes: array of TShape): Double;
var
  I: Integer;
begin
  Result := 0;
  for I := 0 to High(Shapes) do
    Result := Result + Shapes[I].Area;
end;

var
  Circle: TCircle;
  Plain: TShape;
begin
  Circle := TCircle.Create;
  Plain := TShape.Create;
  Circle.Radius := ParamCount + 1.5;
  Circle.Scale := 2;
  Plain.Scale := ParamCount;
  Plain.Limit := 3;
  WriteLn(Total([Circle, Plain]):0:2);
  WriteLn(Plain.Signed(ParamCount - 7.25):0:2);
  Circle.Free;
  Plain.Free;
end.
